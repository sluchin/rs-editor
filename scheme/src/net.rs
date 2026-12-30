//! `M-x eww` のページの取得と, `M-x compose-mail` の見出しの符号化の組み込みの手続き.

use std::process::Command;

use base64::Engine;
use encoding_rs::{Encoding, UTF_8};

use crate::builtins::{fixed, string};
use crate::error::Error;
use crate::evaluator::Machine;
use crate::html;
use crate::registry::Registry;
use crate::value::Value;

/// 読むページの大きさの上限 (バイト).
const MAX_SIZE: &str = "10000000";

/// 文字コードの宣言を探す, 本文の先頭の長さ.
const SNIFF: usize = 4096;

/// 見出しの符号化の 1 語に入れる文字の数 (1 行が 75 桁を超えないように).
const WORD_CHARS: usize = 10;

fn fail<T>(message: impl Into<String>) -> Result<T, Error> {
    Err(Error::from(message.into()))
}

/// `text` の `charset=` の値.
fn charset(text: &str) -> Option<&'static Encoding> {
    let lower = text.to_ascii_lowercase();
    let (_, after) = lower.split_once("charset=")?;
    let label: String = after
        .trim_start_matches(['"', '\''])
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || "-_:.".contains(*c))
        .collect();
    Encoding::for_label(label.as_bytes())
}

/// 取得したページ.
#[derive(Debug, PartialEq)]
struct Response {
    /// 転送の後の URL.
    url: String,
    /// 中身の型 (分からなければ, 中身から決める).
    content_type: String,
    /// 文字コードを解いた中身.
    body: String,
}

/// curl の出力 (中身, 型の行, URL の行) を読みます.
fn parse_output(output: &[u8]) -> Option<Response> {
    let mut lines = output.rsplitn(3, |b| *b == b'\n');
    let url = String::from_utf8_lossy(lines.next()?).into_owned();
    let content_type = String::from_utf8_lossy(lines.next()?).to_ascii_lowercase();
    let body = lines.next()?;
    let head = String::from_utf8_lossy(&body[..body.len().min(SNIFF)]).into_owned();
    let encoding = charset(&content_type)
        .or_else(|| charset(&head))
        .unwrap_or(UTF_8);
    // 端末の制御の文字は, 表示しない
    let body: String = encoding
        .decode(body)
        .0
        .chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
        .collect();
    let mime = content_type.split(';').next().unwrap_or("").trim();
    let content_type = match mime {
        "" if body.trim_start().starts_with('<') => "text/html",
        "" => "text/plain",
        mime => mime,
    }
    .to_string();
    Some(Response {
        url,
        content_type,
        body,
    })
}

/// curl (`program`) で URL を読みます. シェルは通しません.
fn retrieve(program: &str, url: &str) -> Result<Response, Error> {
    let lower = url.to_ascii_lowercase();
    let protocols = if lower.starts_with("file:") {
        "=file"
    } else if lower.starts_with("http://") || lower.starts_with("https://") {
        "=http,https"
    } else {
        return fail(format!("Unsupported URL: {url}"));
    };
    let output = Command::new(program)
        .args(["--silent", "--show-error", "--location", "--compressed"])
        .args(["--max-time", "30", "--max-filesize", MAX_SIZE])
        .args(["--proto", protocols, "--proto-redir", "=http,https"])
        .args(["--user-agent", "rseditor"])
        .args(["--write-out", "\n%{content_type}\n%{url_effective}"])
        // curl は, 空白のある URL を受け付けない
        .args(["--", &url.replace(' ', "%20")])
        .output()
        .map_err(|e| Error::from(format!("{program}: {e}")))?;
    if !output.status.success() {
        return fail(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }
    parse_output(&output.stdout).map_or_else(|| fail(format!("{program}: no response")), Ok)
}

/// `(url-retrieve-internal URL PROGRAM)`: (URL 型 中身) を返します.
fn url_retrieve(_: &mut Machine, name: &str, args: Vec<Value>) -> Result<Value, Error> {
    let [url, program] = fixed(name, args)?;
    let response = retrieve(string(name, &program)?, string(name, &url)?)?;
    Ok(Value::List(
        [response.url, response.content_type, response.body]
            .into_iter()
            .map(Value::String)
            .collect(),
    ))
}

/// `(shr--render HTML BASE WIDTH)`: (題名 本文 リンク) を返します. リンクは (始まり 終わり URL).
fn shr_render(_: &mut Machine, name: &str, args: Vec<Value>) -> Result<Value, Error> {
    let [source, base, width] = fixed(name, args)?;
    let Value::Number(width) = width else {
        return fail(format!("{name}: width must be a number"));
    };
    let page = html::render(
        string(name, &source)?,
        string(name, &base)?,
        width.max(20.0) as usize,
    );
    let links = page
        .links
        .into_iter()
        .map(|(start, end, url)| {
            Value::List(
                [
                    Value::Number(start as f64),
                    Value::Number(end as f64),
                    Value::String(url),
                ]
                .into_iter()
                .collect(),
            )
        })
        .collect();
    Ok(Value::List(
        [
            Value::String(page.title),
            Value::String(page.text),
            Value::List(links),
        ]
        .into_iter()
        .collect(),
    ))
}

/// `(url-hexify-string STRING)`: URL に使えない文字を `%XX` にします.
fn url_hexify(_: &mut Machine, name: &str, args: Vec<Value>) -> Result<Value, Error> {
    let [text] = fixed(name, args)?;
    let encoded = string(name, &text)?
        .bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
                char::from(b).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect();
    Ok(Value::String(encoded))
}

/// `(mail-encode-header STRING)`: ASCII でない見出しの値を, RFC 2047 の形にします.
fn mail_encode_header(_: &mut Machine, name: &str, args: Vec<Value>) -> Result<Value, Error> {
    let [text] = fixed(name, args)?;
    let text = string(name, &text)?;
    if text.is_ascii() {
        return Ok(Value::String(text.to_string()));
    }
    let chars: Vec<char> = text.chars().collect();
    let words: Vec<String> = chars
        .chunks(WORD_CHARS)
        .map(|chunk| {
            let chunk: String = chunk.iter().collect();
            let encoded = base64::engine::general_purpose::STANDARD.encode(chunk);
            format!("=?UTF-8?B?{encoded}?=")
        })
        .collect();
    Ok(Value::String(words.join("\n ")))
}

/// このモジュールの組み込みの手続きを登録します.
pub fn register(registry: &mut Registry) {
    crate::register!(registry,
        "mail-encode-header" => mail_encode_header,
        "shr--render" => shr_render,
        "url-hexify-string" => url_hexify,
        "url-retrieve-internal" => url_retrieve,
    );
}
