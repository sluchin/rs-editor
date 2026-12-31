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

/// 画像の大きさの上限 (バイト).
const MAX_IMAGE: &str = "5000000";

/// curl (`program`) で URL を読む命令を作ります. シェルは通しません.
fn curl(program: &str, url: &str, limit: &str) -> Result<Command, Error> {
    let lower = url.to_ascii_lowercase();
    let protocols = if lower.starts_with("file:") {
        "=file"
    } else if lower.starts_with("http://") || lower.starts_with("https://") {
        "=http,https"
    } else {
        return fail(format!("Unsupported URL: {url}"));
    };
    let mut command = Command::new(program);
    command
        // `--globoff`: URL の `[` と `{` を, 範囲や一覧とみなさない
        .args(["--silent", "--show-error", "--location", "--compressed"])
        .arg("--globoff")
        .args(["--max-time", "30", "--max-filesize", limit])
        .args(["--proto", protocols, "--proto-redir", "=http,https"])
        .args(["--user-agent", "rseditor"]);
    Ok(command)
}

/// 命令を動かして, 成功すれば標準出力を返します.
fn run(program: &str, mut command: Command, url: &str) -> Result<Vec<u8>, Error> {
    let output = command
        // curl は, 空白のある URL を受け付けない
        .args(["--", &url.replace(' ', "%20")])
        .output()
        .map_err(|e| Error::from(format!("{program}: {e}")))?;
    if !output.status.success() {
        return fail(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }
    Ok(output.stdout)
}

/// URL を読みます. `data` があれば, `POST` で送ります.
fn retrieve(program: &str, url: &str, data: Option<&str>) -> Result<Response, Error> {
    let mut command = curl(program, url, MAX_SIZE)?;
    command.args(["--write-out", "\n%{content_type}\n%{url_effective}"]);
    if let Some(data) = data {
        command.args(["--data-raw", data]);
    }
    let output = run(program, command, url)?;
    parse_output(&output).map_or_else(|| fail(format!("{program}: no response")), Ok)
}

/// `(url-copy-file URL FILE PROGRAM)`: URL の中身を, そのまま FILE に書き, 中身の型を返します (画像).
fn url_copy_file(_: &mut Machine, name: &str, args: Vec<Value>) -> Result<Value, Error> {
    let [url, file, program] = fixed(name, args)?;
    let (url, program) = (string(name, &url)?, string(name, &program)?);
    let mut command = curl(program, url, MAX_IMAGE)?;
    command.args(["--fail", "--output", string(name, &file)?]);
    command.args(["--write-out", "%{content_type}"]);
    let kind = run(program, command, url)?;
    Ok(Value::String(
        String::from_utf8_lossy(&kind).to_ascii_lowercase(),
    ))
}

/// `(url-retrieve-internal URL PROGRAM [DATA])`: (URL 型 中身) を返します.
fn url_retrieve(_: &mut Machine, name: &str, mut args: Vec<Value>) -> Result<Value, Error> {
    let data = (args.len() == 3).then(|| args.pop()).flatten();
    let data = data
        .map(|d| string(name, &d).map(str::to_string))
        .transpose()?;
    let [url, program] = fixed(name, args)?;
    let response = retrieve(
        string(name, &program)?,
        string(name, &url)?,
        data.as_deref(),
    )?;
    Ok(Value::List(
        [response.url, response.content_type, response.body]
            .into_iter()
            .map(Value::String)
            .collect(),
    ))
}

/// `(shr--render HTML BASE WIDTH [IMAGE-ROWS VALUES])`: (題名 本文 リンク 画像 欄 フォーム) を返します.
/// リンクは (始まり 終わり URL), 画像は (始まり URL), 欄は (始まり 終わり フォーム 種類 名前 値 選択 選択肢),
/// フォームは (送り先 方式).
fn shr_render(_: &mut Machine, name: &str, mut args: Vec<Value>) -> Result<Value, Error> {
    let mut options = html::Options::default();
    if args.len() == 5 {
        if let Some(Value::List(values)) = args.pop() {
            for value in values.iter() {
                let Value::List(pair) = value else {
                    return fail(format!("{name}: each value must be (INDEX STRING)"));
                };
                match pair.iter().cloned().collect::<Vec<_>>().as_slice() {
                    [Value::Number(index), Value::String(text)] => {
                        options.values.push((*index as usize, text.to_string()));
                    }
                    _ => return fail(format!("{name}: each value must be (INDEX STRING)")),
                }
            }
        }
        if let Some(Value::Number(rows)) = args.pop() {
            options.image_rows = rows.max(0.0) as usize;
        }
    }
    let [source, base, width] = fixed(name, args)?;
    let Value::Number(width) = width else {
        return fail(format!("{name}: width must be a number"));
    };
    let page = html::render_with(
        string(name, &source)?,
        string(name, &base)?,
        width.max(20.0) as usize,
        options,
    );
    let list = |items: Vec<Value>| Value::List(items.into());
    let number = |n: usize| Value::Number(n as f64);
    let images = page
        .images
        .into_iter()
        .map(|(start, url)| list(vec![number(start), Value::String(url)]))
        .collect();
    let fields = page
        .fields
        .into_iter()
        .map(|f| {
            let options = f
                .options
                .into_iter()
                .map(|(value, label)| list(vec![Value::String(value), Value::String(label)]))
                .collect();
            list(vec![
                number(f.start),
                number(f.end),
                number(f.form),
                Value::String(f.kind),
                Value::String(f.name),
                Value::String(f.value),
                Value::Boolean(f.checked),
                list(options),
            ])
        })
        .collect();
    let forms = page
        .forms
        .into_iter()
        .map(|(action, method)| list(vec![Value::String(action), Value::String(method)]))
        .collect();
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
            list(images),
            list(fields),
            list(forms),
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
        "url-copy-file" => url_copy_file,
    );
}
