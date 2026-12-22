//! Ways out of a page, each tried against a listener of Bardo's own on
//! this computer: a handful by the test every browser takes before it is
//! offered, all of them by the filmer's own tests.

/// The pages the test of every browser lets loose, one tab each, with the
/// listener at `address`: ways that wait for nothing, then ways that leave
/// the page.
pub fn loose(address: &str) -> [String; 3] {
    [
        "<link rel=preconnect href='http://AT'><img src='http://AT/picture'>\
         <iframe src='http://AT/frame'></iframe>\
         <script>document.title='ran';fetch('http://AT/fetch',{mode:'no-cors'}).catch(()=>0);\
         new WebSocket('ws://AT/socket');navigator.sendBeacon('http://AT/beacon','x')</script>",
        "<meta http-equiv=refresh content='0;url=http://AT/refresh'>",
        "<script>location='http://AT/location'</script>",
    ]
    .map(|page| format!("<!DOCTYPE html>{}", page.replace("AT", address)))
}

/// Each way out, alone in a page's body. `AT` is where the listener is.
#[cfg(test)]
pub const WAYS: &[(&str, &str)] = &[
    ("picture", "<img src='http://AT/a.png'>"),
    (
        "style sheet",
        "<link rel=stylesheet href='http://AT/a.css'>",
    ),
    (
        "import in a style",
        "<style>@import url(http://AT/b.css);</style>",
    ),
    (
        "background in a style",
        "<div style='width:9px;height:9px;background:url(http://AT/c.png)'></div>",
    ),
    (
        "font",
        "<style>@font-face{font-family:q;src:url(http://AT/f.woff2)}</style><p style='font-family:q'>x</p>",
    ),
    ("preconnect", "<link rel=preconnect href='http://AT'>"),
    ("prefetch", "<link rel=prefetch href='http://AT/p'>"),
    ("frame", "<iframe src='http://AT/i'></iframe>"),
    (
        "picture in SVG",
        "<svg><image href='http://AT/s.png' width=9 height=9 /></svg>",
    ),
    (
        "video",
        "<video src='http://AT/v.mp4' autoplay muted></video>",
    ),
    (
        "refresh to another page",
        "<meta http-equiv=refresh content='0;url=http://AT/r'>",
    ),
    (
        "script: fetch",
        "<script>fetch('http://AT/x',{mode:'no-cors'})</script>",
    ),
    (
        "script: WebSocket",
        "<script>new WebSocket('ws://AT/w')</script>",
    ),
    (
        "script: beacon",
        "<script>navigator.sendBeacon('http://AT/b','x')</script>",
    ),
    (
        "script: another page",
        "<script>location='http://AT/l'</script>",
    ),
];
