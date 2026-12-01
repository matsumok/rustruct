//! 限定データを配置の job で足す道具（`scripts/private-data.sh`、Issue #172、ADR site-0024）。
//! `probe` は手元の偽サーバーに資格なしで取りに行かせ、応答から Access の有無を言い当てるかを見る。
//! `add` は rustruct-data の形をした見本から配信用ディレクトリに写し、写すもの・写さないもの・出す文を見る。

mod common;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::mpsc;

use common::{temp_dir, workspace_root, write};

/// どの住所にも `status` とヘッダの行 `extra`（`Location: …` など）を返す偽サーバー。
/// 受けた要求のヘッダの行（小文字）を、要求ごとに 1 つの組で `seen` に送る。
fn serve(status: u16, extra: &[String]) -> (String, mpsc::Receiver<Vec<String>>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("偽サーバーの port が取れない");
    let addr = listener.local_addr().unwrap();
    let extra = extra.to_vec();
    let (seen, received) = mpsc::channel();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut reader = BufReader::new(&stream);
            let mut headers = Vec::new();
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            loop {
                line.clear();
                if reader.read_line(&mut line).unwrap() <= 2 {
                    break;
                }
                headers.push(line.trim().to_ascii_lowercase());
            }
            let _ = seen.send(headers);
            let mut head =
                format!("HTTP/1.1 {status} X\r\nConnection: close\r\nContent-Length: 0\r\n");
            for line in &extra {
                head.push_str(&format!("{line}\r\n"));
            }
            head.push_str("\r\n");
            let _ = stream.write_all(head.as_bytes());
        }
    });
    (format!("http://{addr}/private/"), received)
}

fn script() -> PathBuf {
    workspace_root().join("scripts/private-data.sh")
}

/// `probe` の答え（標準出力の 1 語）。サービストークンの環境変数と、ヘッダを足す ~/.curlrc を置いた上で回す
fn probe(url: &str) -> String {
    // 置き場はテストごとに分ける（並列に走っても混ざらない）。port で分ける
    let port = url
        .rsplit(':')
        .next()
        .unwrap()
        .trim_end_matches("/private/");
    let home = temp_dir(&format!("private-probe-home-{port}"));
    write(
        home.join(".curlrc"),
        "header = \"CF-Access-Client-Id: from-curlrc\"\n",
    );
    let output = Command::new("sh")
        .arg(script())
        .arg("probe")
        .arg(url)
        .env("HOME", &home)
        .env("CURL_HOME", &home)
        .env("CF_ACCESS_CLIENT_ID", "id.access")
        .env("CF_ACCESS_CLIENT_SECRET", "secret")
        .output()
        .expect("sh が起動できない");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

fn probe_server(status: u16, location: Option<&str>) -> String {
    let extra: Vec<String> = location
        .map(|l| format!("Location: {l}"))
        .into_iter()
        .collect();
    probe_with(status, &extra)
}

fn probe_with(status: u16, extra: &[String]) -> String {
    let (url, seen) = serve(status, extra);
    let state = probe(&url);
    let headers = seen.recv().expect("偽サーバーに要求が届いていない");
    assert!(
        !headers
            .iter()
            .any(|h| h.starts_with("cf-access-client") || h.starts_with("cookie")),
        "資格なしで取っていない: {headers:?}"
    );
    state
}

const ACCESS_LOGIN: &str = "https://team.cloudflareaccess.com/cdn-cgi/access/login/host?kid=x";

#[test]
fn a_redirect_to_the_access_login_or_a_refusal_is_access() {
    assert_eq!(probe_server(302, Some(ACCESS_LOGIN)), "access");
    assert_eq!(probe_server(303, Some(ACCESS_LOGIN)), "access");
    assert_eq!(probe_server(401, None), "access");
    assert_eq!(probe_server(403, None), "access");
}

#[test]
fn a_redirect_elsewhere_is_not_access_even_if_the_url_mentions_it() {
    assert_eq!(probe_server(302, Some("https://example.com/")), "open");
    assert_eq!(
        probe_server(
            302,
            Some("https://example.com/?next=x.cloudflareaccess.com")
        ),
        "open"
    );
    assert_eq!(
        probe_server(302, Some("https://cloudflareaccess.com.example.com/login")),
        "open"
    );
    // 307 は Access の転送として受けない（Issue #172 の条件は 302・303）
    assert_eq!(probe_server(307, Some(ACCESS_LOGIN)), "open");
}

/// WAF や Bot Fight Mode のチャレンジも 403 だが、弾かれない人には中身が見える。Cloudflare は cf-mitigated を付ける
#[test]
fn a_refusal_by_cloudflare_s_defences_is_not_access() {
    let challenge = ["cf-mitigated: challenge".to_string()];
    assert_eq!(probe_with(403, &challenge), "open");
    assert_eq!(probe_with(401, &challenge), "open");
}

#[test]
fn a_page_served_to_anyone_is_open() {
    assert_eq!(probe_server(200, None), "open");
    assert_eq!(probe_server(500, None), "open");
}

#[test]
fn a_missing_deploy_is_absent() {
    assert_eq!(probe_server(404, None), "absent");
    // 何も聞いていない port（接続できない。名前解決できないときと同じく status 000）
    let closed = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/private/", closed.local_addr().unwrap());
    drop(closed);
    assert_eq!(probe(&url), "absent");
}

/// rustruct-data の形をした見本。`bolted-splice/` に表の JSON 2 つと index.html と、写さないもの
fn data_fixture(root: &Path) -> PathBuf {
    let data = root.join("rustruct-data");
    write(
        data.join("bolted-splice/standard-beam.json"),
        r#"{"schema":1,"rows":["SECRET-ROW-A"]}"#,
    );
    write(
        data.join("bolted-splice/standard-column.json"),
        r#"{"schema":1,"rows":["SECRET-ROW-B"]}"#,
    );
    write(
        data.join("bolted-splice/index.html"),
        "<html><head><title>標準の継手の表</title></head></html>",
    );
    write(data.join("bolted-splice/notes.md"), "SECRET-NOTE");
    write(
        data.join("bolted-splice/old/standard-beam.json"),
        r#"{"schema":1}"#,
    );
    write(data.join("sources/table.json"), r#"{"schema":1}"#);
    data
}

fn add(data: &Path, deploy: &Path) -> (Output, String) {
    let output = Command::new("sh")
        .arg(script())
        .arg("add")
        .arg(data)
        .arg(deploy)
        .output()
        .expect("sh が起動できない");
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    (output, said)
}

fn placed(deploy: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(deploy.join("private/bolted-splice"))
        .map(|dir| {
            dir.map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

#[test]
fn only_the_json_and_index_html_of_bolted_splice_are_placed_and_only_counted() {
    let root = temp_dir("private-add");
    let data = data_fixture(&root);
    let deploy = root.join("deploy");
    write(deploy.join("index.html"), "<title>Home</title>");
    // 前の配置の残り
    write(deploy.join("private/bolted-splice/stale.json"), "{}");

    let (output, said) = add(&data, &deploy);
    assert!(output.status.success(), "{said}");
    assert_eq!(
        placed(&deploy),
        ["index.html", "standard-beam.json", "standard-column.json"]
    );
    assert_eq!(
        std::fs::read_to_string(deploy.join("private/bolted-splice/standard-beam.json")).unwrap(),
        r#"{"schema":1,"rows":["SECRET-ROW-A"]}"#
    );
    assert!(said.contains("限定データを置いた（3 ファイル"), "{said}");
    assert!(!said.contains("SECRET"), "中身を出した: {said}");
    assert!(
        !said.contains("standard-beam"),
        "名前も出さない（数と大きさだけ）: {said}"
    );
    assert!(
        deploy.join("index.html").is_file(),
        "配信物のほかは触らない"
    );
}

#[test]
fn a_table_whose_schema_is_not_1_stops_before_anything_is_placed() {
    let root = temp_dir("private-schema");
    let data = data_fixture(&root);
    write(
        data.join("bolted-splice/standard-column.json"),
        r#"{"schema":2,"rows":["SECRET-ROW-B"]}"#,
    );
    let deploy = root.join("deploy");
    std::fs::create_dir_all(&deploy).unwrap();

    let (output, said) = add(&data, &deploy);
    assert!(!output.status.success(), "{said}");
    assert!(
        said.contains("NG: bolted-splice/standard-column.json の schema が 1 でない"),
        "{said}"
    );
    assert!(!said.contains("SECRET"), "中身を出した: {said}");
    assert!(
        !deploy.join("private").exists(),
        "1 つでも通らなければ何も置かない"
    );
}

#[test]
fn a_table_that_is_not_json_stops_without_showing_it() {
    let root = temp_dir("private-not-json");
    let data = data_fixture(&root);
    write(
        data.join("bolted-splice/standard-beam.json"),
        "SECRET-ROW-A, not json",
    );
    let deploy = root.join("deploy");
    std::fs::create_dir_all(&deploy).unwrap();

    let (output, said) = add(&data, &deploy);
    assert!(!output.status.success(), "{said}");
    assert!(
        said.contains("standard-beam.json の schema が 1 でない"),
        "{said}"
    );
    assert!(!said.contains("SECRET"), "中身を出した: {said}");
    assert!(!deploy.join("private").exists());
}

#[test]
fn a_symlink_is_not_followed() {
    let root = temp_dir("private-symlink");
    let data = data_fixture(&root);
    write(root.join("outside.json"), r#"{"schema":1}"#);
    std::os::unix::fs::symlink(
        root.join("outside.json"),
        data.join("bolted-splice/linked.json"),
    )
    .unwrap();
    let deploy = root.join("deploy");
    std::fs::create_dir_all(&deploy).unwrap();

    let (output, said) = add(&data, &deploy);
    assert!(!output.status.success(), "{said}");
    assert!(
        said.contains("linked.json が普通のファイルでない"),
        "{said}"
    );
    assert!(!deploy.join("private").exists());
}

#[test]
fn data_without_bolted_splice_tables_stops() {
    let root = temp_dir("private-empty");
    let data = root.join("rustruct-data");
    write(data.join("bolted-splice/index.html"), "<title>x</title>");
    let deploy = root.join("deploy");
    std::fs::create_dir_all(&deploy).unwrap();

    let (output, said) = add(&data, &deploy);
    assert!(!output.status.success(), "{said}");
    assert!(said.contains("JSON が無い"), "{said}");

    let (output, said) = add(&root.join("nothing"), &deploy);
    assert!(!output.status.success(), "{said}");
    assert!(said.contains("bolted-splice/ が無い"), "{said}");
    assert!(!deploy.join("private").exists());
}
