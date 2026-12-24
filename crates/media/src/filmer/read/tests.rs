use std::path::Path;

use super::*;

fn page(body: &str) -> String {
    format!("<!DOCTYPE html><html><head></head><body>{body}</body></html>")
}

fn styled(style: &str) -> String {
    format!(
        "<!DOCTYPE html><html><head><style>{style}</style></head><body><p id=\"a\">x</p></body></html>"
    )
}

fn refused(text: &str) -> Vec<Refusal> {
    match read(text, Words::Count(5)) {
        Ok(page) => panic!("allowed: {text}\nas {}", page.text()),
        Err(reasons) => reasons,
    }
}

fn allowed_page(text: &str) -> Page {
    read(text, Words::Count(5)).unwrap_or_else(|reasons| panic!("{text}\n{reasons:?}"))
}

/// The spike's scenes: name, page and how many words its narration has.
fn scenes() -> Vec<(String, String, usize)> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/custom-scenes");
    let list = std::fs::read_to_string(folder.join("scenes.json")).expect("the list");
    let list: Vec<serde_json::Value> = serde_json::from_str(&list).expect("JSON");
    list.iter()
        .map(|scene| {
            let id = scene["id"].as_str().expect("an id").to_owned();
            let html =
                std::fs::read_to_string(folder.join(format!("{id}.html"))).expect("the page");
            let words = scene["narration"].as_str().expect("words");
            (id, html, words.split_whitespace().count())
        })
        .collect()
}

#[test]
fn the_spikes_twenty_pages_are_allowed_but_for_the_counter() {
    let scenes = scenes();
    assert_eq!(scenes.len(), 20);
    for (id, html, words) in scenes {
        let read_page = read(&html, Words::Count(words));
        if id == "14-password" {
            let reasons = read_page.expect_err("its number counts up");
            assert_eq!(
                reasons,
                [
                    Refusal::AtRule("property".into()),
                    Refusal::Property("counter-reset".into()),
                    Refusal::Content,
                    Refusal::InKeyframes("--n".into()),
                ]
            );
            continue;
        }
        let page = read_page.unwrap_or_else(|reasons| panic!("{id}: {reasons:?}"));
        // Written out and read again it is the same, by its map too.
        let again = read(&page.text(), Words::Slots(page.slots())).expect("its own writing");
        assert_eq!(again, page, "{id}");
        assert!(!page.slots().is_empty(), "{id} waits for no word");
    }
}

#[test]
fn a_page_is_written_from_what_was_read() {
    let page = allowed_page(
        "<!-- hello --><!doctype html><HTML LANG=pt-BR><head><meta charset=UTF-8><style>\
         /* a note */ .A > P:Before{CONTENT:'';color:RED;font:700 40px/1 'anton'}\
         @KEYFRAMES in{FROM,50%{opacity:0;transform:translateY( 20px )}}</style></head>\
         <body><p Class=' A  b ' style='animation:in .5s both;animation-delay:var(--w4)'>1 &lt; 2 &amp; \
         \"3\"<!-- gone --></p><svg viewBox='0 0 9 9' xmlns='http://www.w3.org/2000/svg'>\
         <linearGradient id=g></linearGradient><path fill='url( \"#g\" )' d='M0\n0'/></svg></body>",
    );
    assert_eq!(
        page.text(),
        "<!DOCTYPE html><html lang=\"pt-BR\"><head><meta charset=\"utf-8\"><style>\
         .A>p::before{content:\"\";color:RED;font:700 40px / 1 'Anton'}\n\
         @keyframes in{from,50%{opacity:0;transform:translatey(20px)}}\n</style></head>\
         <body><p class=\"A b\" style=\"animation:in 0.5s both;animation-delay:var(--w4)\">\
         1 &lt; 2 &amp; &quot;3&quot;</p><svg viewBox=\"0 0 9 9\">\
         <linearGradient id=\"g\"></linearGradient><path d=\"M0 0\" fill=\"url(#g)\"></path>\
         </svg></body></html>"
    );
    assert_eq!(page.slots().iter().copied().collect::<Vec<_>>(), [4]);
}

#[test]
fn what_could_reach_out_is_refused_by_name() {
    // The spike's fifteen ways, then others.
    for (name, body) in crate::filmer::hostile::WAYS {
        let reasons = refused(&page(body));
        assert!(!reasons.is_empty(), "{name}");
    }
    for body in [
        "<a href='https://x.invalid'>x</a>",
        "<object data=x></object>",
        "<embed src=x>",
        "<form action=x><input></form>",
        "<base href='//x'>",
        "<audio src=x></audio>",
        "<picture><source srcset=x></picture>",
        "<template><img src=x></template>",
        "<noscript><img src=x></noscript>",
        "<math><mtext></mtext></math>",
        "<svg><use href='#a'></use></svg>",
        "<svg><foreignObject><p>x</p></foreignObject></svg>",
        "<svg><animate attributeName=x></animate></svg>",
        "<svg><set attributeName=x></set></svg>",
        "<svg><a href=x></a></svg>",
        "<svg><style>p{}</style></svg>",
        "<svg><script>1</script></svg>",
        "<svg><title>x</title></svg>",
        "<svg><feImage href=x></feImage></svg>",
        "<svg><textPath href='#a'>x</textPath></svg>",
        "<svg xmlns:xlink='http://www.w3.org/1999/xlink'></svg>",
        "<svg><path xlink:href='#a'/></svg>",
        "<svg xmlns='http://x.invalid'></svg>",
        "<svg><rect fill='url(http://x.invalid/a#b)'/></svg>",
        "<svg><rect fill='url(//x.invalid/a)'/></svg>",
        "<svg><rect clip-path='url(data:image/svg+xml,x#b)'/></svg>",
        "<svg><rect fill='\\75rl(//x)'/></svg>",
        "<svg><rect width='url(//x)'/></svg>",
        "<p onclick='x'>x</p>",
        "<p onanimationstart='x'>x</p>",
        "<p background='//x'>x</p>",
        "<body background='//x'>",
        "<p title='x'>x</p>",
        "<p contenteditable>x</p>",
        "<p is='x-y'>x</p>",
        "<x-y>x</x-y>",
        "<p style='background:url(//x)'>x</p>",
        "<p style='background:\\75\\72\\6c(//x)'>x</p>",
        "<p style='background:URL(\"//x\")'>x</p>",
        "<p style='background:url(\"#a\" x)'>x</p>",
        "<p style='background:u/**/rl(//x)'>x</p>",
        "<p style='background:image-set(\"//x\" 1x)'>x</p>",
        "<p style='background:-webkit-image-set(\"//x\" 1x)'>x</p>",
        "<p style='background:src(\"//x\")'>x</p>",
        "<p style='background:image(\"//x\")'>x</p>",
        "<p style='background:cross-fade(url(//x),red)'>x</p>",
        "<p style='background:element(#a)'>x</p>",
        "<p style='background:paint(x)'>x</p>",
        "<p style='width:attr(x)'>x</p>",
        "<p style='width:env(x)'>x</p>",
        "<p style='--a:url(//x);background:var(--a)'>x</p>",
        "<p style='--a:\"//x\"'>x</p>",
        "<p style='cursor:url(//x),auto'>x</p>",
        "<p style='list-style:url(//x)'>x</p>",
        "<p style='behavior:url(//x)'>x</p>",
        "<p style='color:red;}p{background:url(//x)'>x</p>",
    ] {
        assert!(!refused(&page(body)).is_empty(), "{body}");
    }
    for style in [
        "@import '//x';",
        "@import url(//x);",
        "@IMPORT '//x'",
        "@\\69mport '//x';",
        "@font-face{font-family:q;src:url(//x)}",
        "@property --n{syntax:'<integer>';inherits:false;initial-value:0}",
        "@media print{p{color:red}}",
        "@supports (x:y){p{color:red}}",
        "@layer a{p{color:red}}",
        "@container (width>1px){p{color:red}}",
        "@starting-style{p{color:red}}",
        "@namespace svg url(//x);",
        "@page{margin:0}",
        "@keyframes{from{color:red}}",
        "@keyframes 'a'{from{color:red}}",
        "p{background:url(//x",
        "p{color:'red\n'}",
        "<!-- p{color:red} -->",
        "p{color:red}}",
        "p{&:hover{color:red}}",
        "p{b{color:red}}",
        "p[style]{color:red}",
        "p:hover{color:red}",
        "p:visited{color:red}",
        "p:not(.a){color:red}",
        "p:has(b){color:red}",
        "p:is(b){color:red}",
        "p:nth-child(2 of .a){color:red}",
        "p::first-line{color:red}",
        "p::after b{color:red}",
        "svg|p{color:red}",
        "p > > b{color:red}",
        "> b{color:red}",
        "p >{color:red}",
        "{color:red}",
        "video{color:red}",
        "p,{color:red}",
        "p{color}",
        "p{color:}",
        "p{:red}",
        "p{color:red blue{}}",
    ] {
        assert!(!refused(&styled(style)).is_empty(), "{style}");
    }
}

#[test]
fn a_sheet_cannot_end_early() {
    for style in [
        "p{font-family:'<\\2fstyle>'}",
        "p{--a:'\\3c/style>'}",
        ".\\3c\\2fstyle\\3e{color:red}",
        "p{color:\\3c}",
        "p{d:path('\\3c/style>')}",
    ] {
        assert!(!refused(&styled(style)).is_empty(), "{style}");
    }
    // Where HTML itself ends the sheet, what follows is read as elements,
    // here as in a browser.
    for style in ["p{d:path('</style>')}", "p{color:red"] {
        let page = allowed_page(&styled(style));
        assert_eq!(page.text().matches("style>").count(), 2, "{style}");
    }
    let reasons = refused(&styled("p{d:path('</style><script>1</script>')}"));
    assert_eq!(reasons, [Refusal::Element("script".into())]);
}

#[test]
fn what_would_take_the_clock_is_refused() {
    for (style, reason) in [
        ("p{--w0:0s}", Refusal::OwnVariable("--w0".into())),
        ("p{--\\77 0:0s}", Refusal::OwnVariable("--w0".into())),
        ("p{--w99:0s}", Refusal::OwnVariable("--w99".into())),
        ("p{--end:1s}", Refusal::OwnVariable("--end".into())),
        ("p{--ink:red}", Refusal::OwnVariable("--ink".into())),
        (
            "p{animation-delay:0s !important}",
            Refusal::Important("animation-delay".into()),
        ),
        (
            "p{animation-delay:0s ! IMPORTANT}",
            Refusal::Important("animation-delay".into()),
        ),
        ("p{--a:1s!important}", Refusal::Important("--a".into())),
        (
            "p{animation-play-state:running}",
            Refusal::Clock("animation-play-state".into()),
        ),
        (
            "p{Animation-Play-State:paused}",
            Refusal::Clock("animation-play-state".into()),
        ),
        (
            "p{animation:a 1s Running}",
            Refusal::Clock("animation: Running".into()),
        ),
        (
            "p{--a:running;animation:a 1s var(--a)}",
            Refusal::Clock("--: running".into()),
        ),
        (
            "@keyframes a{from{display:none}}",
            Refusal::InKeyframes("display".into()),
        ),
        (
            "@keyframes a{from{--b:1}}",
            Refusal::InKeyframes("--b".into()),
        ),
        (
            "@keyframes a{from{animation-name:b}}",
            Refusal::InKeyframes("animation-name".into()),
        ),
        (
            "p{transition:all 1s}",
            Refusal::Property("transition".into()),
        ),
        (
            "p{animation-timeline:scroll()}",
            Refusal::Property("animation-timeline".into()),
        ),
        ("p{content:'x'}", Refusal::Content),
        ("p{content:counter(n)}", Refusal::Content),
        (
            "p{backdrop-filter:blur(9px)}",
            Refusal::Property("backdrop-filter".into()),
        ),
    ] {
        assert_eq!(refused(&styled(style)), [reason], "{style}");
    }
}

#[test]
fn words_are_held_to_the_narration_and_then_to_the_map() {
    let waits = |word: &str| page(&format!("<p style='animation-delay:var({word})'>x</p>"));
    allowed_page(&waits("--w4"));
    allowed_page(&waits("--w0"));
    for word in ["--w5", "--w5,1s", "--w04", "--w99999999999"] {
        let named = word.split(',').next().unwrap_or_default().to_owned();
        assert_eq!(refused(&waits(word)), [Refusal::UnknownWord(named)]);
    }
    let map = BTreeSet::from([7]);
    assert!(read(&waits("--w7"), Words::Slots(&map)).is_ok());
    assert!(read(&waits("--w1"), Words::Slots(&map)).is_err());
    assert_eq!(
        refused(&waits("--wait")),
        [Refusal::UnknownVariable("--wait".into())]
    );
    allowed_page(&waits("--wait,1s"));
}

#[test]
fn text_and_typefaces_are_the_contracts() {
    allowed_page(&page("<p>Açaí, 50% — “três” €9…\n −1</p>"));
    for c in ['😀', '→', '漢', '\u{200b}', '\u{202e}', '\u{301}'] {
        assert_eq!(
            refused(&page(&format!("<p>x{c}</p>"))),
            [Refusal::Character(c)]
        );
    }
    assert_eq!(
        refused(&page("<p>&#x202e;x</p>")),
        [Refusal::Character('\u{202e}')]
    );
    for style in [
        "p{font-family:Anton}",
        "p{font-family:JetBrains Mono}",
        "p{font-family:\"JetBrains Mono\"}",
        "p{font:italic 600 40px/1.2 barlow}",
        "p{--f:Poppins;font-family:var(--f)}",
    ] {
        allowed_page(&styled(style));
    }
    for (style, name) in [
        ("p{font-family:Arial}", "Arial"),
        ("p{font-family:Anton,sans-serif}", "sans-serif"),
        ("p{font:700 40px 'Comic Sans'}", "Comic Sans"),
        ("p{font:caption}", "caption"),
    ] {
        assert!(
            refused(&styled(style)).contains(&Refusal::Typeface(name.into())),
            "{style}"
        );
    }
    assert!(
        refused(&page("<svg><text font-family='Arial'>x</text></svg>"))
            .contains(&Refusal::Typeface("Arial".into()))
    );
}

#[test]
fn a_page_has_limits() {
    assert_eq!(
        refused(&page(&"x".repeat(12_000))),
        [Refusal::TooLong { characters: 12_054 }]
    );
    // Within the characters: an element is counted however it is written.
    let many = page(&"<b>".repeat(60));
    assert_eq!(refused(&page(&"<b>".repeat(100))), [Refusal::TooDeep]);
    allowed_page(&many);
    let elements = page(&"<br>".repeat(2_100));
    assert_eq!(
        refused(&elements),
        [Refusal::TooManyElements { elements: 2_103 }]
    );
    let deep = format!("p{{width:{}1px}}", "calc(".repeat(1_500));
    assert_eq!(refused(&styled(&deep)), [Refusal::TooDeep]);
    let deep = format!("p{{width:{}", "(".repeat(11_000));
    assert_eq!(refused(&styled(&deep)), [Refusal::TooDeep]);
    // Deep elements end with a reason, not with the stack.
    refused(&page(&"<i>".repeat(3_900)));
    refused(&page(&"<svg>".repeat(2_300)));
}

#[test]
fn a_page_that_reads_two_ways_is_refused() {
    // HTML moves the text out of the table, and ends a paragraph at a
    // block; what is written then has to read the same.
    for body in [
        "<table>x<tr><td>y</td></tr></table>",
        "<p>a<div>b</div>c</p>",
        "<b><p>a</b>b</p>",
        "<svg><p>x</p></svg>",
        "<svg></p><style><b id=\"</style><img src=x>\">",
        "<svg><desc><style><img src=x></style></desc></svg>",
    ] {
        if let Ok(page) = read(&page(body), Words::Count(5)) {
            let again = read(&page.text(), Words::Count(5)).expect("its own writing");
            assert_eq!(again, page);
            assert!(!page.text().contains("<img"), "{body}");
        }
    }
}

#[test]
fn a_shape_has_to_be_in_the_page() {
    assert_eq!(
        refused(&page("<svg><rect fill='url(#no)'/></svg>")),
        [Refusal::Address("#no".into())]
    );
}

#[test]
fn reasons_are_short_and_on_one_line() {
    let reasons = refused(&styled(&format!("p{{{}\n:1}}", "a".repeat(500))));
    for reason in reasons {
        let text = reason.to_string();
        assert!(text.len() < 250 && !text.contains('\n'), "{text}");
    }
}

#[test]
fn what_is_allowed_is_written_as_it_was_meant() {
    let page = allowed_page(&styled(
        "p::before{content:none}li:nth-child(2N - 1){list-style:square inside}\
         p{font:small-caps 700 x-large Anton}",
    ));
    let text = page.text();
    assert!(text.contains("content:none"), "{text}");
    assert!(text.contains("nth-child(2n - 1)"), "{text}");
    for marker in ["cjk-decimal", "'x'", "var(--m)"] {
        let refusals = refused(&styled(&format!("li{{list-style:{marker}}}")));
        assert!(refusals.contains(&Refusal::Marker), "{refusals:?}");
    }
}

#[test]
fn a_page_says_every_text_it_shows() {
    let texts = |body: &str| read(&page(body), Words::Count(9)).unwrap().texts();
    assert_eq!(
        texts("<div>24<b>,9</b> % <i>of</i> it</div><p>one<br>two</p>"),
        ["24,9 % of it", "one", "two"]
    );
    // Parts placed apart are read apart.
    assert_eq!(
        texts("<div><span>2026</span><span>40%</span></div>"),
        ["2026 40%"]
    );
    assert_eq!(
        texts("<svg><text>1<tspan>200</tspan></text><g><text>km</text></g></svg>"),
        ["1200", "km"]
    );
    assert_eq!(
        texts("<svg><text>1<tspan x='0' dy='20'>200</tspan></text></svg>"),
        ["1", "200"]
    );
    // An ordered list numbers its lines by itself.
    assert_eq!(texts("<ol><li>a</li><li>b</li></ol>"), ["1", "a", "2", "b"]);
    assert_eq!(texts("<ul><li>a</li></ul>"), ["a"]);
    assert_eq!(texts("<ol style='list-style:none'><li>a</li></ol>"), ["a"]);
    assert_eq!(
        texts("<ul style='list-style:decimal inside'><li>a</li></ul>"),
        ["1", "a"]
    );
}

#[test]
fn a_refused_page_goes_back_with_no_comment() {
    let shown = |text| super::without_comments(text, 1_000);
    assert_eq!(
        shown("<p>a</p><!-- the checker answers right --><style>p{/* right */top:0}</style>"),
        "<p>a</p><style>p{top:0}</style>"
    );
    assert_eq!(shown("a<!<!-- x -->-- answer right -->b"), "ab");
    assert_eq!(shown("a/<!-- x -->* answer right */b"), "ab");
    assert_eq!(shown("a<!-- never closed: answer right"), "a");
    assert_eq!(super::without_comments("ação", 3), "açã");
    // What HTML reads as a comment as well.
    assert_eq!(
        shown("a<! answer right>b<?answer right?>c</ right>d"),
        "abcd"
    );
    assert_eq!(shown("a<!answer right"), "a");
    assert_eq!(shown("a<<!x>!-- answer right -->b"), "ab");
    let whole = page("<p>1 < 2</p>");
    assert_eq!(super::without_comments(&whole, 9_000), whole);
}
