//! Server-rendered pages: app shell (sidebar/topbar) + design tokens.
//! Tokens frozen from old CSS in docs/ui/DESIGN_TOKENS.md (ADR-0001).

/// Escape text for HTML content/attributes.
pub fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

const CSS: &str = r#"
:root{
 --muted:#B5B5C3;--gray:#7E8299;--gray-dark:#3F4254;--primary:#3699FF;
 --light-primary:#E1F0FF;--light-gray:#EBEDF3;--success:#1BC5BD;--light-success:#C9F7F5;
 --info:#8950FC;--light-info:#EEE5FF;--warning:#FFA800;--danger:#F64E60;
 --sidebar-width:275px;--topbar-height:50px;--dark-mode-dark:#23232d;--dark-mode-darker:#151521;
 --dark-mode-lighter-dark:#36364F;--dark-mode-gray:#9899ac;--page-bg:#EEF0F8;
}
*{box-sizing:border-box}html,body{margin:0;font:14px/1.5 sans-serif;background:var(--page-bg);color:var(--gray-dark)}
body.dark-mode{background:var(--dark-mode-darker);color:var(--dark-mode-gray)}
a{color:#1f3b7b;text-decoration:none}a:hover{color:var(--primary)}
.dark-mode a{color:rgb(155,171,225)}
.sidebar{position:fixed;left:0;top:0;bottom:0;width:var(--sidebar-width);background:var(--dark-mode-dark);border-right:1px solid #1b1b28;color:#9a9db0;display:flex;flex-direction:column}
.sidebar-brand{color:#fff!important;font-weight:600;font-size:1.4rem;padding:0 20px;height:var(--topbar-height);display:flex;align-items:center;border-bottom:1px solid var(--dark-mode-lighter-dark)}
.sidebar a.nav{display:flex;gap:12px;align-items:center;padding:9px 25px;min-height:44px;color:#9a9db0}
.sidebar a.nav:hover,.sidebar a.nav.active{color:var(--primary)}
.sidebar-foot{margin-top:auto;padding:12px 25px;color:#5c5e81;font-size:12px}
.topbar{height:var(--topbar-height);margin-left:var(--sidebar-width);background:#fff;border-bottom:1px solid #e3e6ee;display:flex;align-items:center;gap:16px;padding:0 20px}
.dark-mode .topbar{background:var(--dark-mode-darker);border-bottom-color:var(--dark-mode-lighter-dark)}
.main{margin-left:var(--sidebar-width);padding:24px}
.card{background:#fff;border-radius:8px;padding:20px;margin-bottom:20px;box-shadow:0 1px 3px rgb(0 0 0/.06)}
.dark-mode .card{background:transparent;box-shadow:none;border:1px solid rgb(255 255 255/.08)}
table{border-collapse:collapse;width:100%}th,td{padding:8px 10px;border-bottom:1px solid #e6e9f1;text-align:left;vertical-align:top}
.dark-mode th,.dark-mode td{border-bottom-color:rgb(255 255 255/.06)}
input,textarea,select{font:inherit;padding:8px 10px;border:1px solid #cfd3e0;border-radius:6px;background:#fff;color:inherit;width:100%}
.dark-mode input,.dark-mode textarea{background:var(--dark-mode-darker)}
button,.btn{background:var(--primary);color:#fff;border:0;border-radius:6px;padding:8px 16px;cursor:pointer;font:inherit}
button.ghost{background:transparent;color:var(--gray-dark);border:1px solid #cfd3e0}
.muted{color:var(--muted)} form .row{margin-bottom:12px} label{display:block;margin-bottom:4px;font-weight:500}
.right{margin-left:auto}.crumb{font-size:15px}
@media(max-width:800px){.sidebar{left:-275px}.topbar,.main{margin-left:0}}
"#;

/// Full page with sidebar (275px, dark in both modes) and top bar.
pub fn page(title: &str, user: Option<&str>, body: &str) -> String {
    let account = match user {
        Some(name) => format!(
            "<span>{}</span><form method='post' action='/logout' style='display:inline'><button class='ghost'>Sign out</button></form>",
            esc(name)
        ),
        None => "<a href='/login'>Sign in</a> <a href='/signup'>Sign up</a>".to_string(),
    };
    format!(
        "<!doctype html><html lang='en'><head><meta charset='utf-8'><meta name='viewport' content='width=device-width,initial-scale=1'>\
<title>{} · Weld</title><style>{CSS}</style>\
<script>try{{var m=document.cookie.match(/colorMode=(light|dark|auto)/);var mode=(m&&m[1]!=='auto')?m[1]:(matchMedia('(prefers-color-scheme: dark)').matches?'dark':'light');if(mode==='dark')document.documentElement.classList.add('dark-mode');}}catch(e){{}}</script></head>\
<body><script>if(document.documentElement.classList.contains('dark-mode'))document.body.classList.add('dark-mode');</script>\
<aside class='sidebar'><a class='sidebar-brand' href='/'>Weld</a><nav>\
<a class='nav' href='/'>Dashboards</a><a class='nav' href='/~projects'>Projects</a>\
<a class='nav' href='/~pulls'>Pull Requests</a><a class='nav' href='/~issues'>Issues</a>\
<a class='nav' href='/~builds'>Builds</a><a class='nav' href='/~packages'>Packages</a>\
<a class='nav' href='/~workspaces'>Workspaces</a><a class='nav' href='/~code-search/text'>Code Search</a></nav>\
<div class='sidebar-foot'>Weld 0.1.0 (P1)</div></aside>\
<header class='topbar'><span class='crumb'><a href='/~projects'>Projects</a></span><span class='right'><a href='/~notifications' title='Notifications'>🔔</a> {account} \
<a href='/~command-palette' title='Command palette (Ctrl/Cmd-K)'><kbd>⌘</kbd><kbd>K</kbd></a> \
<button class='ghost' id='theme' title='Toggle color mode'>☀/☾</button></span></header>\
<main class='main'>{body}</main>\
<script>document.getElementById('theme').onclick=function(){{var d=document.body.classList.toggle('dark-mode');document.documentElement.classList.toggle('dark-mode',d);document.cookie='colorMode='+(d?'dark':'light')+';path=/;max-age=31536000';}};\
document.addEventListener('keydown',function(e){{if((e.metaKey||e.ctrlKey)&&e.key.toLowerCase()==='k'){{e.preventDefault();location.href='/~command-palette';}}}});</script>\
</body></html>",
        esc(title),
        account = account,
        body = body
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn escapes_html() {
        assert_eq!(esc("<a&\"'>"), "&lt;a&amp;&quot;&#39;&gt;");
    }
    #[test]
    fn page_has_shell_and_theme() {
        let h = page("<x>", Some("alice"), "hi");
        assert!(h.contains("Weld"));
        assert!(h.contains("275px"));
        assert!(h.contains("&lt;x&gt;"));
        assert!(h.contains("alice"));
        assert!(h.contains("colorMode"));
    }
}
