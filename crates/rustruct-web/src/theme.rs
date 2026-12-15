//! `docs/design/tokens.json` → Tailwind v4 の `@theme` ブロックと、Google Fonts の読込 URL の並び。
//!
//! 継ぎ目 B の純粋関数。I/O を持たず、文字列を受けて文字列を返す。`build.rs` がこれを
//! `#[path]` で取り込んで `theme.css` と `fonts.rs` を書き、`cargo test` が同じ関数を
//! tokens.json で検査する。ブラウザにも配信物にも入らない。

use std::fmt;

use serde_json::Value;

/// tokens.json を変換できなかった理由。
#[derive(Debug)]
pub enum Error {
    /// JSON として読めない。
    Json(serde_json::Error),
    /// 期待した形になっていない（キーが無い、型が違う、名前の接頭辞が違う）。
    Shape(String),
    /// `{ink}` のような参照の先が無い、または参照が循環している。
    Reference(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Json(e) => write!(f, "tokens.json を JSON として読めない: {e}"),
            Error::Shape(what) => write!(f, "tokens.json の形が違う: {what}"),
            Error::Reference(what) => write!(f, "tokens.json の参照を解決できない: {what}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Error::Json(e)
    }
}

/// tokens.json の文字列から、Tailwind v4 の `@theme` ブロックを含む CSS を作る。
///
/// 出し方（Tailwind の名前空間 → マークアップのクラス）:
/// - 色 `--color-<役割>`: `bg-paper` `text-ink` `border-line`
/// - 文字 `--text-<役割>` と `--line-height` `--font-weight` `--letter-spacing` の組: `text-body`
/// - 書体 `--font-sans` `--font-mono`: `font-sans` `font-mono`。決まった字だけを読む書体（tokens の `glyphs`）を
///   families の並びの前に置く
/// - 余白 `--spacing-<n>`（tokens の `space-<n>`）: `p-5` `gap-4`
/// - シェルの寸法 `--spacing-<名前>[-<幅>]`（tokens の `layout` の `margin` `gap` `header`）: `px-margin-sm`
///   `md:gap-gap-md` `h-header`
/// - 角丸 `--radius-<n>`（tokens の `radius-<n>`）: `rounded-0` `rounded-8` `rounded-full`
/// - 幅 `--container-<n>`（tokens の `layout` の `width-<n>`）: `max-w-column` `max-w-page`
/// - 切り替わる幅 `--breakpoint-<n>`（tokens の `breakpoint-<n>`）: `md:flex` `lg:px-8`
///
/// 各名前空間の Tailwind 既定値は消すので、tokens.json にない色や大きさのクラスや、`sm:` のような
/// 決めていない切り替わる幅は存在しない。文字の `md` の値は、768px から同じ役割名を `:root` で上書きする。
/// ダークは `<html>` の `data-theme`（ページで選んだ色）を先に見て、無ければ OS 設定に従う。
/// 同じ役割名の色を `:root` で上書きする。
/// 印刷は A4 縦の `@page` と、ダークの後ろに置いた `@media print` の `:root` で色をライトの値に戻す（ADR site-0021）。
pub fn theme_css(tokens_json: &str) -> Result<String, Error> {
    let tokens = Tokens::parse(tokens_json)?;
    let mut out = String::new();

    out.push_str(
        "/* docs/design/tokens.json から生成した Tailwind v4 の @theme。手で編集しない。\n\
         \x20  生成: crates/rustruct-web/build.rs（tokens.json を変えると cargo のビルドで更新される） */\n\n",
    );
    out.push_str(
        "/* ダーク: ページで選んだ色（<html data-theme>）が先、選んでいなければ OS 設定 */\n\
         @custom-variant dark {\n\
         \x20 &:where([data-theme=\"dark\"], [data-theme=\"dark\"] *) {\n    @slot;\n  }\n\
         \x20 @media (prefers-color-scheme: dark) {\n\
         \x20   &:where(:not([data-theme=\"light\"], [data-theme=\"light\"] *)) {\n      @slot;\n    }\n  }\n\
         }\n\n",
    );

    out.push_str(
        "/* 状態: 組み込みの variant が無いもの。ARIA の無い要素の data-state と、今いるページの aria-current と、\n\
         \x20  一覧から選ぶ欄の一覧でキーボードやポインタが指している行の data-highlighted（欄が付ける）。\n\
         \x20  クラスは 1 本にし、状態の差分だけをこの variant で書く（ADR site-0016） */\n\
         @custom-variant error (&[data-state=\"error\"]);\n\
         @custom-variant here (&[aria-current=\"page\"]);\n\
         @custom-variant highlighted (&[data-highlighted=\"true\"]);\n\n",
    );

    // static: クラスで使わない色も変数を出す。図の SVG が `var(--color-seq-3)` で引く（charta の CSS 変数の書き方）
    out.push_str("@theme static {\n");

    out.push_str("  /* 色: 役割名。bg-paper / text-ink / border-line のように使う */\n");
    out.push_str("  --color-*: initial;\n");
    for c in &tokens.colors {
        out.push_str(&format!("  --color-{}: {};\n", c.name, c.light));
    }
    out.push_str("}\n\n");

    out.push_str("@theme {\n");
    out.push_str("  /* 書体: font-sans / font-mono */\n");
    out.push_str("  --font-serif: initial;\n");
    for f in &tokens.families {
        out.push_str(&format!("  --font-{}: {};\n", f.name, f.font_family()));
    }

    out.push_str(
        "\n  /* 文字: 役割ごとに大きさ・行送り・太さ・字間の組。text-body のように使う */\n",
    );
    out.push_str("  --text-*: initial;\n");
    for s in &tokens.text_styles {
        out.push_str(&format!("  --text-{}: {};\n", s.name, s.font_size));
        out.push_str(&format!(
            "  --text-{}--line-height: {};\n",
            s.name, s.line_height
        ));
        out.push_str(&format!(
            "  --text-{}--font-weight: {};\n",
            s.name, s.font_weight
        ));
        if let Some(tracking) = &s.letter_spacing {
            out.push_str(&format!(
                "  --text-{}--letter-spacing: {tracking};\n",
                s.name
            ));
        }
    }

    out.push_str("\n  /* 余白: space-<n> を p-<n> / gap-<n> / m-<n> で使う */\n");
    out.push_str("  --spacing: initial;\n");
    for (name, value) in &tokens.spacing {
        out.push_str(&format!("  --spacing-{name}: {value};\n"));
    }
    out.push_str("  /* シェルの寸法: 画面左右の余白・列の区切りの空き・ヘッダーの高さ。px-margin-sm / md:gap-gap-md / h-header */\n");
    for (name, value) in &tokens.shell {
        out.push_str(&format!("  --spacing-{name}: {value};\n"));
    }
    out.push_str(
        "  /* 一覧から選ぶ欄の一覧の高さ: 欄と同じ高さ（h-6）の行 8 つ。max-h-listbox */\n",
    );
    out.push_str(&format!(
        "  --spacing-listbox: {}px;\n",
        listbox_height(&tokens)?
    ));

    out.push_str("\n  /* 角丸: radius-<n> を rounded-<n> で使う */\n");
    out.push_str("  --radius-*: initial;\n");
    for (name, value) in &tokens.radius {
        out.push_str(&format!("  --radius-{name}: {value};\n"));
    }

    out.push_str("\n  /* 幅: width-<n> を max-w-<n> / w-<n> で使う */\n");
    out.push_str("  --container-*: initial;\n");
    for (name, value) in &tokens.widths {
        out.push_str(&format!("  --container-{name}: {value};\n"));
    }
    // 本文の箱: 1単位の列2つと、間の区切り（線と左右の空き）から導く。空きは table.rs の Columns と同じ
    // layout の gap（iPad gap-md → max-w-page、PC gap-lg → lg:max-w-page-lg）
    for (name, gap) in [("page", "gap-md"), ("page-lg", "gap-lg")] {
        out.push_str(&format!(
            "  --container-{name}: {}px;\n",
            page_width(&tokens, gap)?
        ));
    }

    out.push_str("\n  /* 切り替わる幅: breakpoint-<n> を <n>: で使う。決めた幅だけ */\n");
    out.push_str("  --breakpoint-*: initial;\n");
    for (name, value) in &tokens.breakpoints {
        out.push_str(&format!("  --breakpoint-{name}: {value};\n"));
    }

    out.push_str("}\n\n");

    out.push_str("/* 768px から: 大きな文字と Notes の本文だけ大きくする（ADR site-0007） */\n");
    out.push_str(":root {\n  @variant md {\n");
    for s in &tokens.text_styles {
        if let Some(md) = &s.md {
            out.push_str(&format!("    --text-{}: {};\n", s.name, md.font_size));
            out.push_str(&format!(
                "    --text-{}--line-height: {};\n",
                s.name, md.line_height
            ));
        }
    }
    out.push_str("  }\n}\n\n");

    out.push_str("/* ダーク: 同じ役割名の色を切り替える。フォームとスクロールバーも color-scheme で合わせる */\n");
    out.push_str(":root {\n  color-scheme: light;\n  @variant dark {\n    color-scheme: dark;\n");
    for c in &tokens.colors {
        out.push_str(&format!("    --color-{}: {};\n", c.name, c.dark));
    }
    out.push_str("  }\n}\n\n");

    out.push_str(
        "/* 印刷: A4 縦、余白 12mm（ADR site-0021）。本文の幅 186mm に 1 単位の 2 列と space-4 が入る */\n\
         @page {\n  size: A4 portrait;\n  margin: 12mm;\n}\n\n",
    );
    out.push_str(
        "/* 印刷は必ずライトの色。ダークで開いていても、同じ :root をダークの指定より後ろに置いて戻す */\n",
    );
    out.push_str("@media print {\n  :root {\n    color-scheme: light;\n");
    for c in &tokens.colors {
        out.push_str(&format!("    --color-{}: {};\n", c.name, c.light));
    }
    out.push_str("  }\n}\n");

    Ok(out)
}

/// tokens.json の文字列から、図の色と書体の表（`charta::Theme` の素）を Rust のソースにする。
///
/// `COLORS` は (役割名, ライト, ダーク) で参照は解決済み、`FONT_SANS` と `FONT_MONO` は font-family の並び。
/// `build.rs` が `$OUT_DIR/chart_theme.rs` に書き、`chart.rs` が `include!` する。配信物に JSON は入らない。
pub fn chart_theme_rs(tokens_json: &str) -> Result<String, Error> {
    let tokens = Tokens::parse(tokens_json)?;
    let family = |name: &str| {
        tokens
            .families
            .iter()
            .find(|f| f.name == name)
            .map(Family::font_family)
            .ok_or_else(|| Error::Shape(format!("/type/families/{name} が無い")))
    };
    let mut out = String::from(
        "/// 色の (役割名, ライト, ダーク)。tokens.json から build.rs が写した。参照は解決済み。\n\
         pub(crate) const COLORS: &[(&str, &str, &str)] = &[\n",
    );
    for c in &tokens.colors {
        out.push_str(&format!(
            "    ({:?}, {:?}, {:?}),\n",
            c.name, c.light, c.dark
        ));
    }
    out.push_str("];\n");
    out.push_str(&format!(
        "pub(crate) const FONT_SANS: &str = {:?};\npub(crate) const FONT_MONO: &str = {:?};\n",
        family("sans")?,
        family("mono")?
    ));
    Ok(out)
}

/// 本文の1単位（`width-column`）の px の数。図を描くとき、1単位の幅の座標で組むのに使う。
pub fn column_width(tokens_json: &str) -> Result<u32, Error> {
    let tokens = Tokens::parse(tokens_json)?;
    tokens
        .widths
        .iter()
        .find(|(n, _)| n == "column")
        .and_then(|(_, v)| v.strip_suffix("px")?.parse().ok())
        .ok_or_else(|| Error::Shape("width-column が px の整数でない".into()))
}

/// 縦に積む注記 1 行ぶんの高さの px の数: 文字スタイル `label` の行送りと `space-1` の和。計算書の抜粋が、継手の
/// 注記の数だけ姿図の高さの上限を下げるのに使う。
pub fn note_line_height(tokens_json: &str) -> Result<u32, Error> {
    let tokens = Tokens::parse(tokens_json)?;
    let px = |value: &str| value.strip_suffix("px")?.parse::<u32>().ok();
    let line = tokens
        .text_styles
        .iter()
        .find(|t| t.name == "label")
        .and_then(|t| px(&t.line_height))
        .ok_or_else(|| Error::Shape("label の lineHeight が px の整数でない".into()))?;
    let space = tokens
        .spacing
        .iter()
        .find(|(n, _)| n == "1")
        .and_then(|(_, v)| px(v))
        .ok_or_else(|| Error::Shape("space-1 が px の整数でない".into()))?;
    Ok(line + space)
}

/// tokens.json の文字列から、Google Fonts CSS の URL の並びを作る。
///
/// 先頭の URL は families の書体を字を限らずに読む。書体は families の先頭の名前（引用符つきの最初の一つ）、
/// 太さは各書体を使う文字スタイルの `fontWeight` の集合。文字スタイルを足せば必要な太さが自動で増え、使わない
/// 太さは読まない。
///
/// 続く URL は `glyphs` の 1 つずつで、その字だけを `text=` で読む。Google Fonts はその字だけの小さなフォントと、
/// `unicode-range` をその字に限った `@font-face` を返すので、並びの先頭に置いてもほかの字はその書体で描かれない。
/// `text=` は 1 つの URL のすべての書体に掛かるので、families の URL とは分ける。太さは役割の書体と同じ集合。
pub fn google_fonts_urls(tokens_json: &str) -> Result<Vec<String>, Error> {
    let tokens = Tokens::parse(tokens_json)?;
    let weights = |family: &str| -> Option<String> {
        let mut weights: Vec<u64> = tokens
            .text_styles
            .iter()
            .filter(|s| s.family == family)
            .map(|s| s.font_weight)
            .collect();
        weights.sort_unstable();
        weights.dedup();
        let weights: Vec<String> = weights.iter().map(u64::to_string).collect();
        (!weights.is_empty()).then(|| weights.join(";"))
    };
    let mut params = Vec::new();
    for f in &tokens.families {
        let primary = f
            .stack
            .strip_prefix('"')
            .and_then(|s| s.split_once('"'))
            .map(|(name, _)| name)
            .ok_or_else(|| {
                Error::Shape(format!(
                    "families/{} の先頭が引用符つきの書体名でない: {}",
                    f.name, f.stack
                ))
            })?;
        if let Some(weights) = weights(&f.name) {
            params.push(format!(
                "family={}:wght@{weights}",
                primary.replace(' ', "+")
            ));
        }
    }
    let mut urls = vec![css2_url(&params.join("&"))];
    for f in &tokens.families {
        let Some(weights) = weights(&f.name) else {
            continue;
        };
        for g in &f.glyphs {
            urls.push(css2_url(&format!(
                "family={}:wght@{weights}&text={}",
                g.font.replace(' ', "+"),
                percent_encoded(&g.text)
            )));
        }
    }
    Ok(urls)
}

/// Google Fonts の css2 の URL。`query` は `&display=swap` の前に置く問い合わせ。
fn css2_url(query: &str) -> String {
    format!("https://fonts.googleapis.com/css2?{query}&display=swap")
}

/// URL の問い合わせに置ける形。英数字と `-_.~` のほかは UTF-8 のバイトごとに `%XX`。
fn percent_encoded(text: &str) -> String {
    text.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
                char::from(b).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

/// tokens.json のうち、ここで使う部分。参照は解決済み。
struct Tokens {
    colors: Vec<Color>,
    families: Vec<Family>,
    text_styles: Vec<TextStyle>,
    /// `space-<n>` の `<n>` と値。
    spacing: Vec<(String, String)>,
    /// `radius-<n>` の `<n>` と値。
    radius: Vec<(String, String)>,
    /// `layout` の `width-<n>` の `<n>` と値。
    widths: Vec<(String, String)>,
    /// `layout` のシェルの寸法（`margin` `gap` `header`）。画面幅ごとの値は `<名前>-<幅>`（`margin-sm`）、
    /// 1つだけなら `<名前>`（`header`）。値は `space-<n>` の参照を解決した長さ。
    shell: Vec<(String, String)>,
    /// `breakpoint` の `breakpoint-<n>` の `<n>` と値。
    breakpoints: Vec<(String, String)>,
}

/// 色の役割名と、ライト・ダークそれぞれの値。
struct Color {
    name: String,
    light: String,
    dark: String,
}

/// 書体の役割名（`sans` / `mono`）と、その書体の並び。
struct Family {
    name: String,
    /// tokens の families の並び（フォールバック込み）。先頭が字を限らずに読む書体。
    stack: String,
    /// 並びの前に置く、決まった字だけを読む書体（tokens の `glyphs` のうちこの役割のもの）。
    glyphs: Vec<Glyph>,
}

impl Family {
    /// CSS の font-family。決まった字だけを読む書体を先に、families の並びを後に置く。
    fn font_family(&self) -> String {
        self.glyphs
            .iter()
            .map(|g| format!("\"{}\", ", g.font))
            .chain(std::iter::once(self.stack.clone()))
            .collect()
    }
}

/// 決まった字だけを読む書体。Google Fonts の `text=` でその字だけを読む。
struct Glyph {
    /// 書体の名前（`IBM Plex Sans`）。
    font: String,
    /// その書体で描く字。
    text: String,
}

/// 文字の役割と、その大きさ・行送り・太さ・字間。
struct TextStyle {
    name: String,
    family: String,
    font_size: String,
    line_height: String,
    font_weight: u64,
    letter_spacing: Option<String>,
    /// 768px からの大きさと行送り。画面幅で変えない役割には無い。
    md: Option<TextSize>,
}

/// 文字の大きさと行送りの組。
struct TextSize {
    font_size: String,
    line_height: String,
}

/// 本文の箱の最大幅（px）。2列（`width-column` × 2）と、間の区切りの線（1px）と、線の左右の空き
/// （`layout` の `gap` の `gap-<幅>` × 2）。2列が収まる幅そのものなので、tokens.json には持たずに導く（ADR site-0007）。
fn page_width(tokens: &Tokens, gap: &str) -> Result<u32, Error> {
    let px = |list: &[(String, String)], name: &str, what: &str| -> Result<u32, Error> {
        list.iter()
            .find(|(n, _)| n == name)
            .and_then(|(_, v)| v.strip_suffix("px")?.parse().ok())
            .ok_or_else(|| Error::Shape(format!("{what} が px の整数でない")))
    };
    let column = px(&tokens.widths, "column", "width-column")?;
    let gutter = px(&tokens.shell, gap, gap)?;
    Ok(column * 2 + gutter * 2 + 1)
}

/// 一覧から選ぶ欄の一覧の高さ（px）。行の高さは欄と同じ `space-6`（`h-6`）で、8 行。行の高さと行の数から
/// 決まるので、tokens.json には持たずに導く（ADR site-0022）
fn listbox_height(tokens: &Tokens) -> Result<u32, Error> {
    let row: u32 = tokens
        .spacing
        .iter()
        .find(|(n, _)| n == "6")
        .and_then(|(_, v)| v.strip_suffix("px")?.parse().ok())
        .ok_or_else(|| Error::Shape("space-6 が px の整数でない".into()))?;
    Ok(row * 8)
}

impl Tokens {
    fn parse(tokens_json: &str) -> Result<Self, Error> {
        let v: Value = serde_json::from_str(tokens_json)?;
        let spacing = scale(&v, "/spacing/tokens", "space-")?;
        let (widths, shell) = layout(&v, &spacing)?;
        Ok(Tokens {
            colors: colors(&v)?,
            families: families(&v)?,
            text_styles: text_styles(&v)?,
            spacing,
            radius: scale(&v, "/radius/tokens", "radius-")?,
            widths,
            shell,
            breakpoints: scale(&v, "/breakpoint/tokens", "breakpoint-")?,
        })
    }
}

fn colors(v: &Value) -> Result<Vec<Color>, Error> {
    let raw: Vec<Color> = array(v, "/color/tokens")?
        .iter()
        .map(|t| {
            Ok(Color {
                name: str_at(t, "/name")?.to_string(),
                light: str_at(t, "/value/light")?.to_string(),
                dark: str_at(t, "/value/dark")?.to_string(),
            })
        })
        .collect::<Result<_, Error>>()?;

    raw.iter()
        .map(|c| {
            Ok(Color {
                name: c.name.clone(),
                light: resolve(&c.light, |n| {
                    raw.iter().find(|o| o.name == n).map(|o| &o.light)
                })?,
                dark: resolve(&c.dark, |n| {
                    raw.iter().find(|o| o.name == n).map(|o| &o.dark)
                })?,
            })
        })
        .collect()
}

/// `{ink}` のような参照を、同じテーマの値で置き換える。参照の先が参照でもよい。
fn resolve<'a>(
    value: &'a str,
    lookup: impl Fn(&str) -> Option<&'a String>,
) -> Result<String, Error> {
    let mut current = value;
    let mut visited: Vec<&str> = Vec::new();
    while let Some(name) = current.strip_prefix('{').and_then(|s| s.strip_suffix('}')) {
        if visited.contains(&name) {
            return Err(Error::Reference(format!("{value} の参照が循環している")));
        }
        visited.push(name);
        current = lookup(name)
            .ok_or_else(|| Error::Reference(format!("{value} の参照先 {name} が無い")))?;
    }
    Ok(current.to_string())
}

/// families の並びと、`/type/glyphs`（無ければ空）の字だけを読む書体を役割ごとに束ねたもの。
fn families(v: &Value) -> Result<Vec<Family>, Error> {
    let glyphs: &[Value] = match v.pointer("/type/glyphs") {
        None => &[],
        Some(_) => array(v, "/type/glyphs")?,
    };
    let mut families: Vec<Family> = at(v, "/type/families")?
        .as_object()
        .ok_or_else(|| Error::Shape("/type/families がオブジェクトでない".into()))?
        .iter()
        .map(|(name, stack)| {
            Ok(Family {
                name: name.clone(),
                stack: stack
                    .as_str()
                    .ok_or_else(|| Error::Shape(format!("/type/families/{name} が文字列でない")))?
                    .to_string(),
                glyphs: Vec::new(),
            })
        })
        .collect::<Result<_, Error>>()?;
    for g in glyphs {
        let role = str_at(g, "/family")?;
        let family = families
            .iter_mut()
            .find(|f| f.name == role)
            .ok_or_else(|| {
                Error::Shape(format!("/type/glyphs の family {role} が families に無い"))
            })?;
        family.glyphs.push(Glyph {
            font: str_at(g, "/font")?.to_string(),
            text: str_at(g, "/text")?.to_string(),
        });
    }
    Ok(families)
}

fn text_styles(v: &Value) -> Result<Vec<TextStyle>, Error> {
    let mut styles = Vec::new();
    for group in array(v, "/type/groups")? {
        let family = str_at(group, "/family")?;
        for s in array(group, "/styles")? {
            let name = str_at(s, "/name")?;
            styles.push(TextStyle {
                name: name.to_string(),
                family: family.to_string(),
                font_size: str_at(s, "/fontSize")?.to_string(),
                line_height: str_at(s, "/lineHeight")?.to_string(),
                font_weight: at(s, "/fontWeight")?
                    .as_u64()
                    .ok_or_else(|| Error::Shape(format!("{name} の fontWeight が整数でない")))?,
                letter_spacing: s
                    .pointer("/letterSpacing")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                md: match s.pointer("/md") {
                    None => None,
                    Some(md) => Some(TextSize {
                        font_size: str_at(md, "/fontSize")?.to_string(),
                        line_height: str_at(md, "/lineHeight")?.to_string(),
                    }),
                },
            });
        }
    }
    Ok(styles)
}

/// `<prefix><n>` という名前と値の並び（余白・角丸・幅）。接頭辞を外した `<n>` を返す。
fn scale(v: &Value, pointer: &str, prefix: &str) -> Result<Vec<(String, String)>, Error> {
    array(v, pointer)?
        .iter()
        .map(|t| {
            let name = str_at(t, "/name")?;
            let n = name.strip_prefix(prefix).ok_or_else(|| {
                Error::Shape(format!("{pointer} の {name} が {prefix} で始まっていない"))
            })?;
            Ok((n.to_string(), str_at(t, "/value")?.to_string()))
        })
        .collect()
}

/// 名前と値の並び。
type Scale = Vec<(String, String)>;

/// `layout` を、幅（`width-<n>`）とシェルの寸法に分ける。シェルの寸法の値は `{space-<n>}` の参照か、
/// 画面幅（`sm` `md` `lg`）ごとの参照のオブジェクト。参照は `spacing` の値に置き換える。
fn layout(v: &Value, spacing: &[(String, String)]) -> Result<(Scale, Scale), Error> {
    let lookup = |name: &str| {
        let n = name.strip_prefix("space-")?;
        spacing.iter().find(|(s, _)| s == n).map(|(_, value)| value)
    };
    let mut widths = Vec::new();
    let mut shell = Vec::new();
    for t in array(v, "/layout/tokens")? {
        let name = str_at(t, "/name")?;
        if let Some(n) = name.strip_prefix("width-") {
            widths.push((n.to_string(), str_at(t, "/value")?.to_string()));
            continue;
        }
        match at(t, "/value")? {
            Value::String(value) => shell.push((name.to_string(), resolve(value, lookup)?)),
            Value::Object(by_width) => {
                for (width, value) in by_width {
                    let value = value.as_str().ok_or_else(|| {
                        Error::Shape(format!(
                            "/layout/tokens の {name} の {width} が文字列でない"
                        ))
                    })?;
                    shell.push((format!("{name}-{width}"), resolve(value, lookup)?));
                }
            }
            _ => {
                return Err(Error::Shape(format!(
                    "/layout/tokens の {name} の値が文字列でもオブジェクトでもない"
                )));
            }
        }
    }
    Ok((widths, shell))
}

fn at<'a>(v: &'a Value, pointer: &str) -> Result<&'a Value, Error> {
    v.pointer(pointer)
        .ok_or_else(|| Error::Shape(format!("{pointer} が無い")))
}

fn array<'a>(v: &'a Value, pointer: &str) -> Result<&'a [Value], Error> {
    at(v, pointer)?
        .as_array()
        .map(Vec::as_slice)
        .ok_or_else(|| Error::Shape(format!("{pointer} が配列でない")))
}

fn str_at<'a>(v: &'a Value, pointer: &str) -> Result<&'a str, Error> {
    at(v, pointer)?
        .as_str()
        .ok_or_else(|| Error::Shape(format!("{pointer} が文字列でない")))
}

/// Issue #10 の継ぎ目 B: tokens.json の文字列 → `@theme` 文字列。
/// `docs/design/tokens.json` そのものを固定資料として読む。期待値は tokens.json に書いてある値。
#[cfg(test)]
mod tests {
    use super::{chart_theme_rs, column_width, google_fonts_urls, note_line_height, theme_css};
    use serde_json::Value;

    const TOKENS: &str = include_str!("../../../docs/design/tokens.json");

    fn css() -> String {
        theme_css(TOKENS).expect("tokens.json から @theme を生成できる")
    }

    fn tokens() -> Value {
        serde_json::from_str(TOKENS).unwrap()
    }

    /// `@variant dark { ... }` の中身。@theme の外にあって、同じ役割名を上書きする。
    fn dark_block(css: &str) -> &str {
        let start = css.find("@variant dark {").expect("@variant dark が無い");
        let rest = &css[start..];
        let end = rest.find("\n  }").expect("@variant dark が閉じていない");
        &rest[..end]
    }

    #[test]
    fn every_color_token_comes_out_under_its_role_name_with_its_light_and_dark_values() {
        let css = css();
        let dark = dark_block(&css);
        let colors = tokens()["color"]["tokens"].as_array().unwrap().clone();
        assert!(colors.len() >= 39, "tokens.json の色が減っている");
        for t in colors {
            let name = t["name"].as_str().unwrap();
            let light = t["value"]["light"].as_str().unwrap();
            let dark_value = t["value"]["dark"].as_str().unwrap();
            if light.starts_with('{') {
                continue; // 参照は次のテストで見る
            }
            let line = format!("--color-{name}: {light};");
            assert!(css.contains(&line), "{line} が無い:\n{css}");
            let line = format!("--color-{name}: {dark_value};");
            assert!(dark.contains(&line), "ダーク側に {line} が無い:\n{dark}");
        }
        // 代表値をリテラルで
        assert!(css.contains("--color-paper: #ffffff;"));
        assert!(css.contains("--color-muted: #60646c;"));
        assert!(dark.contains("--color-paper: #111113;"));
        assert!(dark.contains("--color-ink: #edeef0;"));
        assert!(dark.contains("--color-muted: #b0b4ba;"));
    }

    #[test]
    fn a_reference_like_ink_is_resolved_to_the_referenced_value_on_both_themes() {
        let css = css();
        assert!(
            css.contains("--color-chart-3: #1c2024;"),
            "ライトの chart-3 が ink の値でない:\n{css}"
        );
        assert!(!css.contains("{ink}"), "参照が残っている:\n{css}");
        let dark = dark_block(&css);
        assert!(
            dark.contains("--color-chart-3: #edeef0;"),
            "ダークの chart-3 が ink のダーク値でない:\n{dark}"
        );
    }

    #[test]
    fn dark_follows_the_os_setting_unless_the_page_chose_a_theme() {
        let css = css();
        let variant = css
            .find("@custom-variant dark {")
            .map(|at| {
                &css[at..at
                    + css[at..]
                        .find("\n}\n")
                        .expect("@custom-variant が閉じていない")]
            })
            .unwrap_or_else(|| panic!("@custom-variant dark が無い:\n{css}"));
        // 選んだダークは OS に依らず、OS のダークは選んだライトに負ける（ui-decisions「画面幅」の切り替え）
        for part in [
            r#"&:where([data-theme="dark"], [data-theme="dark"] *)"#,
            "@media (prefers-color-scheme: dark)",
            r#"&:where(:not([data-theme="light"], [data-theme="light"] *))"#,
        ] {
            assert!(variant.contains(part), "{part} が無い:\n{variant}");
        }
    }

    /// 組み込みの variant が無い状態は、要素の属性で選ぶ variant に書く: ARIA の無い要素の `data-state` と、
    /// 今いるページの `aria-current`（ADR site-0016）。
    /// 任意値の `data-[state=…]:` は使わない
    #[test]
    fn states_without_a_built_in_variant_come_out_as_custom_variants_on_the_element_itself() {
        let css = css();
        for line in [
            r#"@custom-variant error (&[data-state="error"]);"#,
            r#"@custom-variant here (&[aria-current="page"]);"#,
            r#"@custom-variant highlighted (&[data-highlighted="true"]);"#,
        ] {
            assert!(css.contains(line), "{line} が無い:\n{css}");
        }
        // 組み込みの open:（<details> の [open]）を上書きしない
        assert!(!css.contains("@custom-variant open"), "{css}");
    }

    /// `@media print { ... }` の中身。ダークの指定より後ろにあって、同じ役割名をライトの値に戻す。
    fn print_block(css: &str) -> &str {
        let start = css.find("@media print {").expect("@media print が無い");
        let rest = &css[start..];
        let end = rest.find("\n}\n").expect("@media print が閉じていない");
        &rest[..end]
    }

    /// 印刷は必ずライトの色（ADR site-0021）。ダークで開いていても（OS の設定でも `data-theme="dark"` でも）、
    /// 同じ特定度の `:root` を後ろに置いて、どの色もライトの値に戻す。図の SVG は CSS 変数で引くので一緒に替わる
    #[test]
    fn print_puts_every_color_back_to_its_light_value_after_the_dark_override() {
        let css = css();
        let print = print_block(&css);
        assert!(print.contains(":root {"), "{print}");
        assert!(print.contains("color-scheme: light;"), "{print}");
        let colors = tokens()["color"]["tokens"].as_array().unwrap().clone();
        for t in &colors {
            let name = t["name"].as_str().unwrap();
            let light = format!("--color-{name}: ");
            let in_theme = css
                .lines()
                .find(|l| l.trim_start().starts_with(&light))
                .expect("@theme に色がある")
                .trim();
            assert!(
                print.contains(in_theme),
                "印刷で {name} がライトの値（{in_theme}）でない:\n{print}"
            );
        }
        // 代表値をリテラルで。paper はダークで #111113、印刷ではライトの #ffffff
        assert!(print.contains("--color-paper: #ffffff;"), "{print}");
        assert!(print.contains("--color-chart-3: #1c2024;"), "{print}");
        let dark_at = css.find("@variant dark {").unwrap();
        let print_at = css.find("@media print {").unwrap();
        assert!(
            dark_at < print_at,
            "印刷の色がダークの指定より前にあり、上書きされる"
        );
    }

    /// 印刷の紙は A4 縦、余白 12mm（ADR site-0021）。本文の幅 186mm に、1 単位の 2 列と `space-4` が入る
    #[test]
    fn the_printed_page_is_a4_portrait_with_a_12mm_margin() {
        let css = css();
        assert!(
            css.contains("@page {\n  size: A4 portrait;\n  margin: 12mm;\n}"),
            "{css}"
        );
    }

    #[test]
    fn form_controls_and_scrollbars_follow_the_theme_through_color_scheme() {
        let css = css();
        assert!(css.contains("color-scheme: light;"), "{css}");
        assert!(dark_block(&css).contains("color-scheme: dark;"), "{css}");
    }

    #[test]
    fn only_the_two_breakpoints_in_tokens_exist() {
        let css = css();
        for line in [
            "--breakpoint-*: initial;",
            "--breakpoint-md: 768px;",
            "--breakpoint-lg: 1024px;",
        ] {
            assert!(css.contains(line), "{line} が無い:\n{css}");
        }
    }

    /// `@variant md { ... }` の中身。768px から文字の大きさを上書きする。
    fn md_block(css: &str) -> &str {
        let start = css.find("@variant md {").expect("@variant md が無い");
        let rest = &css[start..];
        let end = rest.find("\n  }").expect("@variant md が閉じていない");
        &rest[..end]
    }

    #[test]
    fn large_text_and_prose_grow_from_the_md_breakpoint_and_nothing_else_does() {
        let css = css();
        let md = md_block(&css);
        for line in [
            "--text-display: 36px;",
            "--text-display--line-height: 48px;",
            "--text-title: 26px;",
            "--text-title--line-height: 36px;",
            "--text-figure: 64px;",
            "--text-figure--line-height: 64px;",
            "--text-prose: 17px;",
            "--text-prose--line-height: 32px;",
        ] {
            assert!(md.contains(line), "768px からの {line} が無い:\n{md}");
        }
        for fixed in [
            "--text-body:",
            "--text-heading:",
            "--text-label:",
            "--text-num:",
        ] {
            assert!(!md.contains(fixed), "{fixed} は画面幅で変えない:\n{md}");
        }
    }

    #[test]
    fn every_text_role_is_a_set_of_size_line_height_weight_and_letter_spacing() {
        let css = css();
        for group in tokens()["type"]["groups"].as_array().unwrap() {
            for s in group["styles"].as_array().unwrap() {
                let name = s["name"].as_str().unwrap();
                for line in [
                    format!("--text-{name}: {};", s["fontSize"].as_str().unwrap()),
                    format!(
                        "--text-{name}--line-height: {};",
                        s["lineHeight"].as_str().unwrap()
                    ),
                    format!("--text-{name}--font-weight: {};", s["fontWeight"]),
                ] {
                    assert!(css.contains(&line), "{line} が無い:\n{css}");
                }
                let tracking = format!("--text-{name}--letter-spacing");
                assert_eq!(
                    css.contains(&tracking),
                    s.get("letterSpacing").is_some(),
                    "{name} の字間の有無が tokens.json と違う:\n{css}"
                );
            }
        }
        // 代表値をリテラルで。wordmark は等幅の 12px / 500、display だけ字間を持つ
        for line in [
            "--text-wordmark: 12px;",
            "--text-wordmark--line-height: 16px;",
            "--text-wordmark--font-weight: 500;",
            "--text-display: 30px;",
            "--text-display--letter-spacing: -0.01em;",
            "--text-figure: 56px;",
        ] {
            assert!(css.contains(line), "{line} が無い:\n{css}");
        }
    }

    #[test]
    fn font_families_come_from_tokens_with_their_glyph_fonts_first_and_their_fallbacks() {
        let css = css();
        assert!(
            css.contains(
                "--font-sans: \"IBM Plex Sans\", \"IBM Plex Sans JP\", \"Hiragino Sans\", \"BIZ UDPGothic\", sans-serif;"
            ),
            "sans が families どおりでない:\n{css}"
        );
        assert!(
            css.contains(
                "--font-mono: \"IBM Plex Mono\", \"SF Mono\", Menlo, Consolas, monospace;"
            ),
            "mono が families どおりでない:\n{css}"
        );
    }

    #[test]
    fn spacing_and_radius_tokens_are_usable_under_tailwinds_namespaces() {
        let css = css();
        for line in [
            "--spacing-0: 0px;",
            "--spacing-1: 4px;",
            "--spacing-2: 8px;",
            "--spacing-3: 12px;",
            "--spacing-4: 16px;",
            "--spacing-5: 20px;",
            "--spacing-6: 28px;",
            "--spacing-7: 40px;",
            "--spacing-8: 48px;",
            "--spacing-9: 80px;",
            "--radius-0: 0px;",
            "--radius-8: 8px;",
            "--radius-full: 9999px;",
        ] {
            assert!(css.contains(line), "{line} が無い:\n{css}");
        }
    }

    #[test]
    fn shell_dimensions_are_usable_under_the_spacing_namespace_by_their_names() {
        // 画面左右の余白 px-margin-sm / md:px-margin-md / lg:px-margin-lg、列の区切りの空き md:gap-gap-md /
        // lg:gap-gap-lg、ヘッダーの高さ h-header。値は tokens.json の参照先の space-<n>
        let css = css();
        for line in [
            "--spacing-margin-sm: 20px;",
            "--spacing-margin-md: 40px;",
            "--spacing-margin-lg: 48px;",
            "--spacing-gap-md: 16px;",
            "--spacing-gap-lg: 80px;",
            "--spacing-header: 48px;",
        ] {
            assert!(css.contains(line), "{line} が無い:\n{css}");
        }
    }

    /// 一覧から選ぶ欄の一覧の高さは、欄と同じ高さ（space-6）の行 8 つ。max-h-listbox で使う
    #[test]
    fn the_listbox_is_eight_rows_as_tall_as_a_field() {
        assert!(css().contains("--spacing-listbox: 224px;"), "{}", css()); // 8 × 28
    }

    #[test]
    fn layout_widths_are_usable_as_tailwind_container_sizes() {
        // 本文の1単位（ui-decisions「列の単位」）。max-w-column / w-column で使う
        assert!(css().contains("--container-column: 335px;"), "{}", css());
        // 本文の箱の最大幅は tokens に無く、1単位と区切りの左右の空きから導く。max-w-page / lg:max-w-page-lg で使う
        assert!(css().contains("--container-page: 703px;"), "{}", css()); // 2 × 335 + 2 × 16 + 1
        assert!(css().contains("--container-page-lg: 831px;"), "{}", css()); // 2 × 335 + 2 × 80 + 1
        // 図の座標の幅も同じ1単位
        assert_eq!(column_width(TOKENS).unwrap(), 335);
    }

    /// 注記 1 行ぶんの高さは、label の行送り 16 と space-1 の 4 の和
    #[test]
    fn a_note_line_is_a_label_line_and_the_smallest_space() {
        assert_eq!(note_line_height(TOKENS).unwrap(), 20);
    }

    #[test]
    fn the_page_width_follows_the_gap_of_the_layout_not_a_fixed_space_step() {
        // gap を space-1 と space-2 にすると、本文の箱は 2 × 335 + 2 × 4 + 1 と 2 × 335 + 2 × 8 + 1
        let json = r##"{"color":{"tokens":[]},"type":{"families":{},"groups":[]},
            "spacing":{"tokens":[{"name":"space-1","value":"4px"},{"name":"space-2","value":"8px"},
                {"name":"space-6","value":"28px"}]},
            "radius":{"tokens":[]},
            "layout":{"tokens":[{"name":"width-column","value":"335px"},
                {"name":"gap","value":{"md":"{space-1}","lg":"{space-2}"}}]},
            "breakpoint":{"tokens":[]}}"##;
        let css = theme_css(json).expect("gap から本文の箱を導ける");
        assert!(css.contains("--container-page: 679px;"), "{css}");
        assert!(css.contains("--container-page-lg: 687px;"), "{css}");
    }

    #[test]
    fn a_layout_reference_to_a_missing_space_step_is_an_error() {
        let json = r##"{"color":{"tokens":[]},"type":{"families":{},"groups":[]},
            "spacing":{"tokens":[]},"radius":{"tokens":[]},
            "layout":{"tokens":[{"name":"header","value":"{space-8}"}]},"breakpoint":{"tokens":[]}}"##;
        let err = theme_css(json).expect_err("参照先が無いのに通った");
        assert!(err.to_string().contains("space-8"), "{err}");
    }

    #[test]
    fn tailwind_defaults_for_the_token_namespaces_are_cleared_so_only_role_names_exist() {
        let css = css();
        for line in [
            "--color-*: initial;",
            "--text-*: initial;",
            "--spacing: initial;",
            "--radius-*: initial;",
        ] {
            assert!(css.contains(line), "{line} が無い:\n{css}");
        }
    }

    #[test]
    fn colors_are_emitted_even_when_no_class_uses_them() {
        // 図の SVG は `var(--color-seq-3)` で引き、クラスには現れない
        let css = css();
        let start = css
            .find("@theme static {")
            .expect("色の @theme static が無い");
        let block = &css[start..start + css[start..].find("\n}").unwrap()];
        assert!(block.contains("--color-*: initial;"));
        assert!(block.contains("--color-seq-3: "), "{block}");
        assert!(block.contains("--color-div-12: "), "{block}");
        assert!(!block.contains("--text-"), "{block}");
    }

    #[test]
    fn chart_theme_is_the_resolved_colors_and_the_two_families() {
        let rs = chart_theme_rs(TOKENS).unwrap();
        assert!(rs.contains(r##"("paper", "#ffffff", "#111113"),"##), "{rs}");
        assert!(rs.contains(r##"("ink", "#1c2024", "#edeef0"),"##), "{rs}");
        // chart-3 は `{ink}` の参照。値になっている
        assert!(
            rs.contains(r##"("chart-3", "#1c2024", "#edeef0"),"##),
            "{rs}"
        );
        assert!(!rs.contains("{ink}"));
        assert!(
            rs.contains("FONT_SANS: &str = \"\\\"IBM Plex Sans\\\", \\\"IBM Plex Sans JP\\\""),
            "{rs}"
        );
        assert!(
            rs.contains("FONT_MONO: &str = \"\\\"IBM Plex Mono\\\""),
            "{rs}"
        );
    }

    #[test]
    fn google_fonts_urls_load_both_plex_families_then_the_prime_alone_in_the_weights_the_styles_use()
     {
        assert_eq!(
            google_fonts_urls(TOKENS).unwrap(),
            [
                "https://fonts.googleapis.com/css2?family=IBM+Plex+Mono:wght@300;400;500&family=IBM+Plex+Sans+JP:wght@300;400;500&display=swap",
                "https://fonts.googleapis.com/css2?family=IBM+Plex+Sans:wght@300;400;500&text=%E2%80%B2&display=swap",
            ]
        );
    }

    #[test]
    fn tokens_without_glyph_fonts_load_the_families_alone() {
        let json = r##"{"color":{"tokens":[]},
            "type":{"families":{"sans":"\"A B\", sans-serif"},"groups":[{"family":"sans","styles":[
                {"name":"body","fontSize":"13px","lineHeight":"22px","fontWeight":400}]}]},
            "spacing":{"tokens":[]},"radius":{"tokens":[]},"layout":{"tokens":[]},"breakpoint":{"tokens":[]}}"##;
        assert_eq!(
            google_fonts_urls(json).unwrap(),
            ["https://fonts.googleapis.com/css2?family=A+B:wght@400&display=swap"]
        );
    }

    #[test]
    fn broken_json_is_an_error_not_a_panic() {
        assert!(theme_css("{ not json").is_err());
    }

    #[test]
    fn a_dangling_reference_is_an_error() {
        let json = r##"{"color":{"tokens":[{"name":"a","value":{"light":"{nope}","dark":"#000"}}]},
            "type":{"families":{},"groups":[]},"spacing":{"tokens":[]},"radius":{"tokens":[]},"layout":{"tokens":[]},"breakpoint":{"tokens":[]}}"##;
        let err = theme_css(json).expect_err("参照先が無いのに通った");
        assert!(err.to_string().contains("nope"), "{err}");
    }

    #[test]
    fn a_reference_cycle_is_an_error() {
        let json = r##"{"color":{"tokens":[
            {"name":"a","value":{"light":"{b}","dark":"#000"}},
            {"name":"b","value":{"light":"{a}","dark":"#000"}}]},
            "type":{"families":{},"groups":[]},"spacing":{"tokens":[]},"radius":{"tokens":[]},"layout":{"tokens":[]},"breakpoint":{"tokens":[]}}"##;
        let err = theme_css(json).expect_err("循環しているのに通った");
        assert!(err.to_string().contains("循環"), "{err}");
    }
}
