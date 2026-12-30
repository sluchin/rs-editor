//! `scheme/src/html.rs` (`M-x eww` の描画) のテスト.

use rseditor_core::scheme::html::{render, resolve, Page};

fn text(html: &str) -> String {
    render(html, "http://h/d/p.html", 70).text
}

#[test]
fn test_render_blocks_and_lists() {
    let html = "<!DOCTYPE html><html><head><title> My\n Page </title><style>p {}</style></head>\
                <body><!-- note --><h1>Head</h1><p>one\n  two</p>\
                <ul><li>a<li>b<ul><li>nested</li></ul></li></ul>\
                <ol><li><p>x</p></li><li>y</li></ol>\
                <pre>\n  pre  text\n  two</pre><blockquote>quoted</blockquote>\
                <table><tr><th>c1</th><td>c2</td></tr><tr><td>c3</td></tr></table>\
                <dl><dt>term</dt><dd>desc</dd></dl>\
                <div>d1<br>d2<br><br>d3</div><SCRIPT>if (a < b) {}</Script>\
                <img alt=\"R&amp;D pic\" src=x><img src=y></body></html>";
    let page = render(html, "", 70);
    assert_eq!(page.title, "My Page");
    assert_eq!(
        page.text,
        "Head\n\none two\n\n* a\n* b\n  * nested\n\n1 x\n\n2 y\n\n  pre  text\n  two\n\n    quoted\n\n\
         c1  c2\nc3\n\nterm\n    desc\nd1\nd2\n\nd3\nR&D pic"
    );
}

#[test]
fn test_render_fills_lines_and_rule() {
    let page = render("<p>aaaa bbbb cccc</p><hr>", "", 9);
    assert_eq!(page.text, "aaaa bbbb\ncccc\n\n---------");
    assert_eq!(
        render("<p>あいうえお。かき", "", 10).text,
        "あいうえお。\nかき"
    );
    assert_eq!(
        render("<ul><li>aaaa bbbb</li></ul>", "", 8).text,
        "* aaaa\n  bbbb"
    );
}

#[test]
fn test_render_entities_and_broken_markup() {
    assert_eq!(
        text("a &lt;&gt;&quot;&apos;&#65;&#x42; &unknown; & &#27;&amp"),
        "a <>\"'AB &unknown; & &#27;&amp"
    );
    let names = "&nbsp;&copy;&reg;&trade;&hellip;&mdash;&ndash;&lsquo;&rsquo;&ldquo;&rdquo;\
                 &laquo;&raquo;&times;&divide;&middot;&bull;&yen;&euro;&pound;&cent;&deg;&plusmn;\
                 &larr;&rarr;&uarr;&darr;";
    assert_eq!(text(names), " ©®™…—–‘’“”«»×÷·•¥€£¢°±←→↑↓");
    assert_eq!(text("1 < 2 <3"), "1 < 2 <3");
    assert_eq!(text("<p title=\"a>b\" x='>'>ok</p><p never closed"), "ok");
    assert_eq!(text("<!-- never closed"), "");
    assert_eq!(text("<style>never closed"), "");
    assert_eq!(render("", "", 70), Page::default());
}

#[test]
fn test_render_links() {
    let page = render(
        "see <a href=\"a.html\">the <b>first</b></a>, <a href=/top>2</a><a name=x>no</a><a href='#f'></a>\
         <a href=last>end",
        "http://h/d/p.html",
        70,
    );
    assert_eq!(page.text, "see the first, 2noend");
    assert_eq!(
        page.links,
        [
            (4, 13, "http://h/d/a.html".to_string()),
            (15, 16, "http://h/top".to_string()),
            (18, 21, "http://h/d/last".to_string()),
        ]
    );
}

#[test]
fn test_resolve() {
    let base = "http://h/a/b/c.html?q=1#top";
    for (href, expected) in [
        ("https://x/y", "https://x/y"),
        ("mailto:a@b", "mailto:a@b"),
        ("#s", "http://h/a/b/c.html?q=1#s"),
        ("?r=2", "http://h/a/b/c.html?r=2"),
        ("//other/z", "http://other/z"),
        ("d.html#x", "http://h/a/b/d.html#x"),
        ("./d", "http://h/a/b/d"),
        ("../d", "http://h/a/d"),
        ("..", "http://h/a/"),
        (".", "http://h/a/b/"),
        ("/r/s?t=/u", "http://h/r/s?t=/u"),
        ("", "http://h/a/b/"),
    ] {
        assert_eq!(resolve(base, href), expected, "{href}");
    }
    assert_eq!(resolve("http://h", "x"), "http://h/x");
    assert_eq!(resolve("file:///a/b.html", "c.html"), "file:///a/c.html");
    assert_eq!(resolve("", "x"), "x");
}

#[test]
fn test_render_break_at_the_start_of_a_line() {
    assert_eq!(text("<pre>a\n<br>b</pre>"), "a\n\nb");
}
