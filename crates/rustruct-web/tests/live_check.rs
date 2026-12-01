//! 配置後のスモークテスト（`scripts/check-live.sh`、Issue #13・#21・#24・#94）そのものを確かめる。
//! 手元に配置先の形をした偽サーバーを立て、スクリプトをそこへ向ける。サーバーとスクリプトはどちらもサンドボックスの中で動く。
//! 偽サーバーは配信用ディレクトリをそのまま配り、配置先の転送と 404 をまね、どのファイルも最初の何回かを 404 にできる
//! （配置で上書きした直後に古い版が返り、新しいアセットやページが届かない、#21・#24 の再現）。

mod common;
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use common::{temp_dir, workspace_root, write};

/// 配信用ディレクトリ（`scripts/stage-deploy.sh` の出力）の形をした見本。
fn deploy_fixture(root: &Path) -> PathBuf {
    let deploy = root.join("deploy");
    for (file, title) in [
        ("index.html", "Home · site"),
        ("tools/index.html", "Tools · site"),
        ("data/index.html", "Data · site"),
        ("data/concrete/index.html", "コンクリート · site"),
        ("404.html", "Not found · site"),
    ] {
        write(
            deploy.join(file),
            &format!("<html><head><title>{title}</title></head><body></body></html>"),
        );
    }
    write(deploy.join("assets/tailwind-dxh1.css"), "");
    write(deploy.join("assets/rustruct-web-dxh1.js"), "");
    write(deploy.join("assets/rustruct-web_bg-dxh1.wasm"), "\0asm");
    deploy
}

/// 配置先の振る舞い（`wrangler.toml` の `auto-trailing-slash` と `404-page`）で `dir` を配る。
/// `/x/` は `x/index.html`、`/x` は `x/index.html` があれば `/x/` へ 307、ファイルはそのまま、無ければ 404.html を 404 で。
/// ファイルのある住所は、それぞれ最初の `first_404s` 回だけ 404 を返す。
fn serve(dir: PathBuf, first_404s: usize) -> String {
    serve_with(dir, first_404s, false)
}

/// [`serve`] に、`/private/` の下を Cloudflare Access で守る形を足したもの。`guard_private` なら、
/// サービストークンのヘッダ（`CF-Access-Client-Id`）の無い要求に Access のログインへの 302 を返す。
/// 名前が `.hangup` で終わる住所には何も返さずに切る（curl は status 000）
fn serve_with(dir: PathBuf, first_404s: usize, guard_private: bool) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("偽サーバーの port が取れない");
    let addr = listener.local_addr().unwrap();
    let mut hits = HashMap::<String, usize>::new();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut line = String::new();
            let mut reader = BufReader::new(&stream);
            reader.read_line(&mut line).unwrap();
            // 残りのヘッダはサービストークンの有無だけ見る
            let mut header = String::new();
            let mut with_token = false;
            while reader.read_line(&mut header).unwrap() > 2 {
                with_token |= header
                    .to_ascii_lowercase()
                    .starts_with("cf-access-client-id:");
                header.clear();
            }
            let path = line.split(' ').nth(1).unwrap_or("/").to_string();
            if path.ends_with(".hangup") {
                continue;
            }
            let times_asked = hits.entry(path.clone()).or_default();
            *times_asked += 1;
            let relative = path.trim_start_matches('/');
            let file = if path.ends_with('/') {
                dir.join(relative).join("index.html")
            } else {
                dir.join(relative)
            };
            let not_found = || std::fs::read(dir.join("404.html")).unwrap();
            let (status, headers, body) =
                if guard_private && path.starts_with("/private/") && !with_token {
                    let login = "https://team.cloudflareaccess.com/cdn-cgi/access/login/x";
                    (302, vec![format!("Location: {login}")], vec![])
                } else if file.is_file() && *times_asked <= first_404s {
                    (404, vec![], not_found())
                } else if file.is_file() {
                    let content_type = match file.extension().and_then(|e| e.to_str()) {
                        Some("html") => "text/html",
                        Some("css") => "text/css",
                        Some("js") => "text/javascript",
                        Some("wasm") => "application/wasm",
                        _ => "application/octet-stream",
                    };
                    let body = std::fs::read(&file).unwrap();
                    (200, vec![format!("Content-Type: {content_type}")], body)
                } else if dir.join(relative).join("index.html").is_file() {
                    (307, vec![format!("Location: {path}/")], vec![])
                } else {
                    (404, vec![], not_found())
                };
            let mut head = format!(
                "HTTP/1.1 {status} X\r\nConnection: close\r\nContent-Length: {}\r\n",
                body.len()
            );
            for header_line in headers {
                head.push_str(&format!("{header_line}\r\n"));
            }
            head.push_str("\r\n");
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(&body);
        }
    });
    format!("http://{addr}")
}

fn check_live(url: &str, deploy: &Path) -> (Output, String) {
    check_live_with(url, deploy, false)
}

/// `with_token` なら、CI と同じくサービストークンを環境変数で渡す（値は偽）
fn check_live_with(url: &str, deploy: &Path, with_token: bool) -> (Output, String) {
    let tmp = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("rustruct-live-{}", url.rsplit(':').next().unwrap()));
    std::fs::create_dir_all(&tmp).unwrap();
    let mut command = Command::new("sh");
    command
        .arg(workspace_root().join("scripts/check-live.sh"))
        .arg(url)
        .arg(deploy)
        .env("CHECK_LIVE_RETRY_SECONDS", "1")
        // 取得物の置き場をテストごとに分ける（並列に走っても混ざらない）
        .env("TMPDIR", &tmp)
        .env_remove("CF_ACCESS_CLIENT_ID")
        .env_remove("CF_ACCESS_CLIENT_SECRET");
    if with_token {
        command
            .env("CF_ACCESS_CLIENT_ID", "id.access")
            .env("CF_ACCESS_CLIENT_SECRET", "secret");
    }
    let output = command.output().expect("sh が起動できない");
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    (output, stdout)
}

#[test]
fn a_site_serving_the_deploy_dir_passes_without_waiting() {
    let deploy = deploy_fixture(&temp_dir("live-ok"));
    let (output, stdout) = check_live(&serve(deploy.clone(), 0), &deploy);
    assert!(output.status.success(), "{stdout}");
    assert!(!stdout.contains("待"), "待たなくてよいのに待った: {stdout}");
}

#[test]
fn a_page_whose_title_differs_from_the_deploy_dir_is_named() {
    let root = temp_dir("live-title");
    let served = deploy_fixture(&root.join("served"));
    let deploy = deploy_fixture(&root.join("expected"));
    write(
        deploy.join("data/concrete/index.html"),
        "<html><head><title>鉄筋 · site</title></head></html>",
    );
    let (output, stdout) = check_live(&serve(served, 0), &deploy);
    assert!(!output.status.success(), "{stdout}");
    assert!(
        stdout.contains("NG: /data/concrete/ の <title> が配信用ディレクトリと違う"),
        "{stdout}"
    );
    assert_eq!(stdout.matches("NG:").count(), 1, "{stdout}");
}

#[test]
fn a_not_found_whose_title_differs_from_the_deploy_dirs_404_html_is_named() {
    let root = temp_dir("live-404");
    let served = deploy_fixture(&root.join("served"));
    let deploy = deploy_fixture(&root.join("expected"));
    write(
        deploy.join("404.html"),
        "<html><head><title>Gone · site</title></head></html>",
    );
    let (output, stdout) = check_live(&serve(served, 0), &deploy);
    assert!(!output.status.success(), "{stdout}");
    assert!(
        stdout.contains("NG: 未知の住所に not-found の本文が無い"),
        "{stdout}"
    );
}

#[test]
fn files_that_404_just_after_a_deploy_are_fetched_again() {
    let deploy = deploy_fixture(&temp_dir("live-once"));
    let (output, stdout) = check_live(&serve(deploy.clone(), 1), &deploy);
    assert!(output.status.success(), "{stdout}");
    // / は最初の接続の確かめで 1 回目を使うので、待つのはそれ以外
    for waited in [
        "/assets/tailwind-dxh1.css は 1 秒待った",
        "/assets/rustruct-web-dxh1.js は 1 秒待った",
        "/assets/rustruct-web_bg-dxh1.wasm は 1 秒待った",
        "/data/ は 1 秒待った",
        "/data/concrete/ は 1 秒待った",
    ] {
        assert!(stdout.contains(waited), "「{waited}」が無い: {stdout}");
    }
}

#[test]
fn files_that_keep_404ing_fail_once_the_retries_run_out() {
    let deploy = deploy_fixture(&temp_dir("live-always"));
    let (output, stdout) = check_live(&serve(deploy.clone(), usize::MAX), &deploy);
    assert!(!output.status.success(), "{stdout}");
    // ファイルは名前順に見る。最初の 1 つで持ち時間を使い切ったら、残りは待たずに判定する
    assert!(
        stdout.contains("/assets/rustruct-web-dxh1.js は 12 秒待った"),
        "{stdout}"
    );
    assert!(
        stdout.contains("NG: /assets/rustruct-web-dxh1.js が 200 でない: 404"),
        "{stdout}"
    );
    assert!(stdout.contains("NG: /data/ が 200 でない: 404"), "{stdout}");
    assert!(
        !stdout.contains("/assets/rustruct-web_bg-dxh1.wasm は"),
        "持ち時間を使い切ったのにまた待った: {stdout}"
    );
}

/// 配置の job が限定データを足した配信用ディレクトリ（`scripts/private-data.sh add`）
fn with_private_data(deploy: &Path) {
    write(
        deploy.join("private/bolted-splice/index.html"),
        "<html><head><title>標準の継手の表</title></head></html>",
    );
    write(
        deploy.join("private/bolted-splice/standard-beam.json"),
        r#"{"schema":1}"#,
    );
}

#[test]
fn private_data_behind_access_passes_with_the_service_token() {
    let deploy = deploy_fixture(&temp_dir("live-private-guarded"));
    with_private_data(&deploy);
    let (output, stdout) = check_live_with(&serve_with(deploy.clone(), 0, true), &deploy, true);
    assert!(output.status.success(), "{stdout}");
    assert!(
        stdout.contains("/private/bolted-splice/ は資格なしで 302"),
        "{stdout}"
    );
}

#[test]
fn private_data_served_without_credentials_is_named() {
    let deploy = deploy_fixture(&temp_dir("live-private-open"));
    with_private_data(&deploy);
    let (output, stdout) = check_live_with(&serve_with(deploy.clone(), 0, false), &deploy, true);
    assert!(!output.status.success(), "{stdout}");
    assert!(
        stdout.contains("NG: /private/bolted-splice/ が資格なしで 200"),
        "{stdout}"
    );
    assert_eq!(stdout.matches("NG:").count(), 1, "{stdout}");
}

/// 接続が切れた（status 000）住所の NG に、前に取った限定データの本文を出さない。curl は 000 のとき保存先を書かない
#[test]
fn a_failed_fetch_after_private_data_does_not_show_it() {
    let deploy = deploy_fixture(&temp_dir("live-private-hangup"));
    with_private_data(&deploy);
    write(
        deploy.join("private/bolted-splice/standard-column.json"),
        r#"{"schema":1,"rows":["SECRET-ROW"]}"#,
    );
    // 名前順で private/ のすぐ後（tools/ の前）
    write(deploy.join("q.hangup"), "x");
    let (output, stdout) = check_live_with(&serve_with(deploy.clone(), 0, true), &deploy, true);
    assert!(!output.status.success(), "{stdout}");
    assert!(
        stdout.contains("NG: /q.hangup が 200 でない: 000"),
        "{stdout}"
    );
    assert!(
        !stdout.contains("SECRET"),
        "限定データの中身を出した: {stdout}"
    );
}

#[test]
fn a_deploy_without_private_data_does_not_look_for_it() {
    let deploy = deploy_fixture(&temp_dir("live-private-none"));
    let (output, stdout) = check_live(&serve(deploy.clone(), 0), &deploy);
    assert!(output.status.success(), "{stdout}");
    assert!(!stdout.contains("資格なし"), "{stdout}");
}

#[test]
fn a_missing_deploy_dir_says_to_stage_first() {
    let deploy = temp_dir("live-none").join("deploy");
    let (output, stdout) = check_live("http://127.0.0.1:9", &deploy);
    assert!(!output.status.success(), "{stdout}");
    assert!(stdout.contains("stage-deploy.sh"), "{stdout}");
}
