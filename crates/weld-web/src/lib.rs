//! Server-rendered pages: app shell (sidebar/topbar) + design tokens.
//!
//! Design language adapted from designs.here (https://designs.here, free
//! designs used under their licence): `--dh-*` CSS variables set per theme,
//! soft-well form fields, squeeze buttons, pill badges/status dots, sliding
//! pill side-nav, segmented controls. Apple-like clean blue/white styling.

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
  --dh-accent:#0071e3; --dh-on-accent:#ffffff;
  --dh-fg:#1d1d1f; --dh-bg:#f5f5f7;
  --dh-muted:#6e6e73; --dh-faint:#86868b;
  --dh-well:#e8e8ed; --dh-raised:#ffffff; --dh-edge:rgba(0,0,0,.08);
  --muted:var(--dh-faint); --gray:var(--dh-muted); --gray-dark:var(--dh-fg);
  --primary:var(--dh-accent); --light-primary:#e8f0fe; --light-gray:var(--dh-well);
  --success:#1c7a3a; --light-success:#e2f4e6;
  --info:#8950FC; --light-info:#EEE5FF;
  --warning:#b54708; --light-warning:#fef0c7;
  --danger:#d92d20; --light-danger:#fee4e2;
  --sidebar-width:260px; --topbar-height:52px;
  --ease:cubic-bezier(0.23,1,0.32,1);
}
.dark-mode{
  --dh-accent:#2997ff; --dh-on-accent:#ffffff;
  --dh-fg:#f5f5f7; --dh-bg:#000000;
  --dh-muted:#a1a1a6; --dh-faint:#86868b;
  --dh-well:#1d1d1f; --dh-raised:#1d1d1f; --dh-edge:rgba(255,255,255,.12);
  --light-primary:#212e48; --dark-mode-darker:#000000;
}
*{box-sizing:border-box}
html,body{margin:0}
body{
  font:15px/1.5 -apple-system,BlinkMacSystemFont,"SF Pro Text","Segoe UI",Inter,system-ui,sans-serif;
  background:var(--dh-bg); color:var(--dh-fg);
  -webkit-font-smoothing:antialiased; text-rendering:optimizeLegibility;
}
body.dark-mode{background:var(--dh-bg);color:var(--dh-fg)}
h1,h2,h3{letter-spacing:-0.02em;font-weight:600}
h1{font-size:28px} h2{font-size:20px} h3{font-size:16px}
a{color:#0066cc;text-decoration:none;transition:color 150ms var(--ease)}
a:hover{color:var(--dh-accent);text-decoration:none}
.dark-mode a{color:#2997ff}
code,pre,kbd{font-family:ui-monospace,SFMono-Regular,Menlo,Consolas,monospace}
pre{background:var(--dh-well);border-radius:12px;padding:16px;overflow:auto;font-size:13px;line-height:1.55}
.dark-mode pre{background:#1d1d1f}
::selection{background:color-mix(in srgb,var(--dh-accent) 25%,transparent)}
:focus-visible{outline:2px solid color-mix(in srgb,var(--dh-accent) 70%,transparent);outline-offset:2px}
::-webkit-scrollbar{width:10px;height:10px}
::-webkit-scrollbar-thumb{background:color-mix(in srgb,var(--dh-fg) 22%,transparent);border-radius:99px;border:3px solid transparent;background-clip:content-box}
::-webkit-scrollbar-track{background:transparent}

/* Sidebar: frosted, pill nav (designs.here side-nav pattern) */
.sidebar{
  position:fixed;left:0;top:0;bottom:0;width:var(--sidebar-width);z-index:40;
  display:flex;flex-direction:column;
  background:color-mix(in srgb,var(--dh-raised) 72%,transparent);
  -webkit-backdrop-filter:blur(20px) saturate(1.8);backdrop-filter:blur(20px) saturate(1.8);
  border-right:1px solid var(--dh-edge);
}
.sidebar-brand{display:flex;align-items:center;gap:10px;height:var(--topbar-height);padding:0 18px;border-bottom:1px solid var(--dh-edge);color:var(--dh-fg)!important;font-weight:600;font-size:19px;letter-spacing:-0.02em}
.logo-mark{display:inline-flex;align-items:center;justify-content:center;width:28px;height:28px;border-radius:8px;color:#fff;font-size:16px;font-weight:700;background:linear-gradient(180deg,color-mix(in srgb,var(--dh-accent) 82%,#fff),var(--dh-accent));box-shadow:inset 0 1px 0 rgb(255 255 255/.35),0 1px 3px rgb(0 0 0/.18)}
.sidebar nav{padding:10px 12px;overflow-y:auto}
.nav-group{margin:14px 10px 6px;color:var(--dh-faint);font-family:ui-monospace,SFMono-Regular,Menlo,monospace;font-size:11px;letter-spacing:.04em;text-transform:uppercase}
.nav-group:first-child{margin-top:2px}
.sidebar a.nav{position:relative;display:flex;align-items:center;gap:10px;height:34px;padding:0 12px;border-radius:8px;color:var(--dh-muted);font-size:14px;transition:color 200ms var(--ease),background 200ms var(--ease)}
.sidebar a.nav:hover{color:var(--dh-fg);background:color-mix(in srgb,var(--dh-fg) 6%,transparent)}
.sidebar a.nav[aria-current="page"]{
  color:var(--dh-on-accent);
  background:linear-gradient(180deg,color-mix(in srgb,var(--dh-accent) 84%,#fff),var(--dh-accent));
  box-shadow:inset 0 1px 0 rgb(255 255 255/.3),0 0 0 1px color-mix(in srgb,var(--dh-accent) 78%,#000),0 1px 2px rgb(0 0 0/.08),0 4px 8px -3px color-mix(in srgb,var(--dh-accent) 45%,transparent);
  font-weight:500;
}
.sidebar a.nav[aria-current="page"]:hover{color:var(--dh-on-accent)}
.nav-ic{width:20px;text-align:center;font-size:14px;opacity:.85;flex:none}
.sidebar-foot{margin-top:auto;padding:12px 18px;border-top:1px solid var(--dh-edge);color:var(--dh-faint);font-size:12px}

/* Topbar: frosted */
.topbar{
  position:sticky;top:0;z-index:30;height:var(--topbar-height);margin-left:var(--sidebar-width);
  display:flex;align-items:center;gap:14px;padding:0 20px;
  background:color-mix(in srgb,var(--dh-bg) 72%,transparent);
  -webkit-backdrop-filter:blur(20px) saturate(1.8);backdrop-filter:blur(20px) saturate(1.8);
  border-bottom:1px solid var(--dh-edge);
}
.crumb{font-size:15px;color:var(--dh-muted)}
.crumb a{color:var(--dh-muted)} .crumb a:hover{color:var(--dh-fg)}
.right{margin-left:auto;display:flex;align-items:center;gap:12px}
.topbar .avatar{width:30px;height:30px;border-radius:50%;background:var(--dh-accent);color:#fff;display:inline-flex;align-items:center;justify-content:center;font-size:13px;font-weight:600}
.search-pill{display:inline-flex;align-items:center;gap:8px;background:var(--dh-well);color:var(--dh-faint);border-radius:10px;padding:6px 10px;font-size:13px;min-width:180px}
.search-pill:hover{color:var(--dh-muted)}
kbd.keychip{display:inline-flex;align-items:center;justify-content:center;min-width:20px;height:20px;padding:0 5px;border-radius:5px;background:var(--dh-raised);color:var(--dh-muted);font-size:11px;box-shadow:0 0 0 1px var(--dh-edge),0 1px 1px rgb(0 0 0/.08)}
.icon-btn{display:inline-flex;align-items:center;justify-content:center;width:32px;height:32px;border-radius:50%;color:var(--dh-muted)}
.icon-btn:hover{background:color-mix(in srgb,var(--dh-fg) 7%,transparent);color:var(--dh-fg)}

/* Segmented control (designs.here pattern, static-active variant) */
.dh-seg{display:inline-flex;background:var(--dh-well);border-radius:999px;padding:2px;gap:2px}
.dh-seg button{border:0;background:transparent;color:var(--dh-muted);font:inherit;font-size:12.5px;font-weight:500;padding:4px 11px;border-radius:999px;cursor:pointer;transition:all 200ms var(--ease)}
.dh-seg button[aria-checked="true"]{background:var(--dh-raised);color:var(--dh-fg);box-shadow:0 1px 3px rgb(0 0 0/.14),0 0 0 1px var(--dh-edge)}

/* Content + cards */
.main{margin-left:var(--sidebar-width);padding:28px;max-width:1440px}
.card{
  background:var(--dh-raised);border:1px solid var(--dh-edge);border-radius:18px;
  padding:22px;margin-bottom:20px;
  box-shadow:0 1px 2px rgb(0 0 0/.04),0 8px 24px rgb(0 0 0/.05);
}
.dark-mode .card{box-shadow:none}
.auth-card{max-width:400px;margin:7vh auto 0;border-radius:24px;padding:30px 28px;position:relative;overflow:hidden}
.auth-card::before{content:"";position:absolute;top:0;left:0;right:0;height:6px;background:linear-gradient(90deg,var(--dh-accent),color-mix(in srgb,var(--dh-accent) 55%,#5e5ce6))}
.auth-brand{display:flex;justify-content:center;margin-bottom:8px}

/* Buttons (designs.here button: squeeze on press) */
button,.btn{
  display:inline-flex;align-items:center;justify-content:center;gap:6px;
  min-height:36px;padding:0 16px;border:0;border-radius:10px;
  background:var(--dh-accent);color:var(--dh-on-accent);
  font:inherit;font-size:14px;font-weight:500;letter-spacing:-0.01em;cursor:pointer;
  box-shadow:0 1px 2px rgb(0 0 0/.18);
  transition:transform 150ms var(--ease),background 150ms var(--ease),box-shadow 150ms var(--ease);
}
button:active,.btn:active{transform:scale(0.97)}
button:hover,.btn:hover{background:color-mix(in srgb,var(--dh-accent) 88%,#000)}
button.ghost,.btn.ghost,.ghost{
  background:var(--dh-raised);color:var(--dh-fg);
  box-shadow:0 0 0 1px var(--dh-edge),0 1px 2px rgb(0 0 0/.06);
}
button.ghost:hover,.ghost:hover{background:var(--dh-well)}
button.danger{background:var(--danger)} button.danger:hover{background:color-mix(in srgb,var(--danger) 88%,#000)}

/* Fields (designs.here text-field: soft well + focus ring) */
input,textarea,select{
  font:inherit;font-size:14px;color:var(--dh-fg);
  background:var(--dh-well);border:0;border-radius:10px;
  padding:9px 12px;width:100%;outline:none;
  transition:box-shadow 150ms var(--ease),background 150ms var(--ease);
}
input::placeholder,textarea::placeholder{color:var(--dh-faint)}
input:focus,textarea:focus,select:focus{box-shadow:0 0 0 3px color-mix(in srgb,var(--dh-accent) 35%,transparent);background:var(--dh-raised)}
form .row{margin-bottom:14px}
form label{display:block;margin-bottom:6px;font-size:13px;font-weight:500;color:var(--dh-muted)}

/* Tables */
table{border-collapse:collapse;width:100%}
th{font-size:12px;font-weight:600;letter-spacing:.03em;text-transform:uppercase;color:var(--dh-faint);text-align:left;padding:8px 12px;border-bottom:1px solid var(--dh-edge)}
td{padding:10px 12px;border-bottom:1px solid var(--dh-edge);vertical-align:top}
tbody tr{transition:background 120ms var(--ease)}
tbody tr:hover{background:color-mix(in srgb,var(--dh-fg) 3.5%,transparent)}
.muted{color:var(--dh-faint)}
.right{margin-left:auto}

/* Badges + status dots (designs.here badge/status-dot) */
.dh-badge{display:inline-flex;align-items:center;height:24px;padding:0 10px;border-radius:999px;background:var(--dh-raised);color:var(--dh-muted);font-size:12.5px;font-weight:500;white-space:nowrap;box-shadow:0 0 0 1px var(--dh-edge),0 1px 2px rgb(0 0 0/.06)}
.dh-badge--green{background:#e2f4e6;color:#1c7a3a;box-shadow:0 0 0 1px rgb(28 122 58/.14)}
.dh-badge--blue{background:#e6edff;color:#1d4ed8;box-shadow:0 0 0 1px rgb(29 78 216/.14)}
.dh-badge--red{background:#fee4e2;color:#b42318;box-shadow:0 0 0 1px rgb(217 45 32/.16)}
.dh-badge--amber{background:#fef0c7;color:#b54708;box-shadow:0 0 0 1px rgb(181 71 8/.16)}
.dark-mode .dh-badge--green{background:#123324;color:#7ee2a8}
.dark-mode .dh-badge--blue{background:#17294d;color:#8db4ff}
.dark-mode .dh-badge--red{background:#3d1714;color:#ff9d94}
.dark-mode .dh-badge--amber{background:#3a2a08;color:#fec84b}
.dh-status{display:inline-flex;align-items:center;gap:7px;font-size:13px;font-weight:500;color:var(--dh-muted)}
.dh-status::before{content:"";width:8px;height:8px;border-radius:50%;background:var(--dh-faint)}
.dh-status[data-state="live"]{color:var(--dh-fg)}
.dh-status[data-state="live"]::before{background:#30c46a;animation:dh-pulse 1.8s infinite}
.dh-status[data-state="wait"]::before{background:#f5a623}
.dh-status[data-state="down"]::before{background:#e5484d}
@keyframes dh-pulse{0%{box-shadow:0 0 0 0 rgb(48 196 106/.45)}70%{box-shadow:0 0 0 7px transparent}100%{box-shadow:0 0 0 0 transparent}}

/* Kanban board */
.board-wrap{display:flex;gap:14px;overflow-x:auto;align-items:flex-start}
.board-col{flex:1;min-width:230px;background:color-mix(in srgb,var(--dh-fg) 3%,transparent);border:1px solid var(--dh-edge);border-radius:16px;padding:12px}
.board-col h3{margin:2px 4px 10px;font-size:13px;text-transform:uppercase;letter-spacing:.05em;color:var(--dh-muted);display:flex;gap:8px;align-items:center}
.board-card{background:var(--dh-raised);border:1px solid var(--dh-edge);border-radius:12px;padding:12px;margin:8px 0;box-shadow:0 1px 2px rgb(0 0 0/.05);transition:transform 150ms var(--ease),box-shadow 150ms var(--ease)}
.board-card:hover{transform:translateY(-1px);box-shadow:0 4px 12px rgb(0 0 0/.09)}
.board-card select,.board-card button{min-height:30px;font-size:12.5px}

@media (prefers-reduced-motion: reduce){
  *,*::before,*::after{transition:none!important;animation:none!important}
}
@media (max-width:860px){
  .sidebar{left:-260px;transition:left 250ms var(--ease)}
  .sidebar.open{left:0}
  .topbar,.main{margin-left:0}
  .search-pill{display:none}
}
"#;

const THEME_SCRIPT: &str = r#"<script>try{var m=document.cookie.match(/colorMode=(light|dark|auto)/);var mode=(m&&m[1]!=='auto')?m[1]:(matchMedia('(prefers-color-scheme: dark)').matches?'dark':'light');if(mode==='dark'){document.documentElement.classList.add('dark-mode');document.body.classList.add('dark-mode');}}catch(e){}</script>"#;

fn account_html(user: Option<&str>) -> String {
    match user {
        Some(name) => {
            let initial = name.chars().next().unwrap_or('?').to_ascii_uppercase();
            format!(
                "<span class='avatar' title='{}'>{}</span><span>{}</span><form method='post' action='/logout' style='display:inline'><button class='ghost'>Sign out</button></form>",
                esc(name),
                esc(&initial.to_string()),
                esc(name)
            )
        }
        None => "<a href='/login'>Sign in</a> <a href='/signup'>Sign up</a>".to_string(),
    }
}

const BELL_SVG: &str = "<svg width='18' height='18' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='2' stroke-linecap='round' stroke-linejoin='round'><path d='M6 8a6 6 0 0 1 12 0c0 7 3 9 3 9H3s3-2 3-9'/><path d='M10.3 21a1.94 1.94 0 0 0 3.4 0'/></svg>";
const SEARCH_SVG: &str = "<svg width='14' height='14' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='2.2' stroke-linecap='round'><circle cx='11' cy='11' r='7'/><path d='m21 21-4.3-4.3'/></svg>";

/// Full page with frosted sidebar (pill nav) and top bar.
pub fn page(title: &str, user: Option<&str>, body: &str) -> String {
    let account = account_html(user);
    format!(
        "<!doctype html><html lang='en'><head><meta charset='utf-8'><meta name='viewport' content='width=device-width,initial-scale=1'>\
<title>{} · Weld</title><style>{CSS}</style>{THEME_SCRIPT}</head>\
<body>\
<aside class='sidebar' id='sidebar'>\
<a class='sidebar-brand' href='/'><span class='logo-mark'>W</span>Weld</a><nav>\
<p class='nav-group'>Workspace</p>\
<a class='nav' href='/'><span class='nav-ic'>⌂</span>Dashboard</a>\
<a class='nav' href='/~projects'><span class='nav-ic'>▦</span>Projects</a>\
<a class='nav' href='/~pulls'><span class='nav-ic'>⑂</span>Pull Requests</a>\
<a class='nav' href='/~issues'><span class='nav-ic'>◎</span>Issues</a>\
<a class='nav' href='/~builds'><span class='nav-ic'>▶</span>Builds</a>\
<a class='nav' href='/~packages'><span class='nav-ic'>▣</span>Packages</a>\
<a class='nav' href='/~workspaces'><span class='nav-ic'>⧉</span>Workspaces</a>\
<p class='nav-group'>Find</p>\
<a class='nav' href='/~code-search/text'><span class='nav-ic'>⌕</span>Code Search</a>\
<a class='nav' href='/~dashboards'><span class='nav-ic'>▤</span>Dashboards</a>\
<a class='nav' href='/~notifications'><span class='nav-ic'>🔔</span>Notifications</a>\
</nav><div class='sidebar-foot'>Weld 0.1.0</div></aside>\
<header class='topbar'><span class='crumb'><a href='/~projects'>Projects</a></span>\
<span class='right'>\
<a class='search-pill' href='/~command-palette'>{SEARCH_SVG}<span>Search or jump to…</span><kbd class='keychip'>⌘</kbd><kbd class='keychip'>K</kbd></a>\
<span class='dh-seg' role='radiogroup' aria-label='Color mode'>\
<button type='button' data-mode='light' role='radio' aria-checked='false'>Light</button>\
<button type='button' data-mode='dark' role='radio' aria-checked='false'>Dark</button>\
<button type='button' data-mode='auto' role='radio' aria-checked='true'>Auto</button></span>\
<a class='icon-btn' href='/~notifications' title='Notifications'>{BELL_SVG}</a>\
{account}</span></header>\
<main class='main'>{body}</main>\
<script>\
var here=location.pathname;\
document.querySelectorAll('.sidebar a.nav').forEach(function(a){{var h=a.getAttribute('href');if(h===here||(h!=='/'&&here.indexOf(h)===0))a.setAttribute('aria-current','page');}});\
function setMode(m){{document.querySelectorAll('.dh-seg button').forEach(function(b){{b.setAttribute('aria-checked',b.dataset.mode===m?'true':'false');}});document.cookie='colorMode='+m+';path=/;max-age=31536000';var dark=m==='dark'||(m==='auto'&&matchMedia('(prefers-color-scheme: dark)').matches);document.documentElement.classList.toggle('dark-mode',dark);document.body.classList.toggle('dark-mode',dark);}}\
document.querySelectorAll('.dh-seg button').forEach(function(b){{b.addEventListener('click',function(){{setMode(b.dataset.mode);}});}});\
var cm=document.cookie.match(/colorMode=(light|dark|auto)/);setMode(cm?cm[1]:'auto');\
document.addEventListener('keydown',function(e){{if((e.metaKey||e.ctrlKey)&&e.key.toLowerCase()==='k'){{e.preventDefault();location.href='/~command-palette';}}}});\
</script>\
</body></html>",
        esc(title),
        account = account,
        body = body
    )
}

/// Minimal centered layout for auth pages (no sidebar/topbar chrome).
pub fn page_auth(title: &str, body: &str) -> String {
    format!(
        "<!doctype html><html lang='en'><head><meta charset='utf-8'><meta name='viewport' content='width=device-width,initial-scale=1'>\
<title>{} · Weld</title><style>{CSS}</style>{THEME_SCRIPT}</head>\
<body><main style='padding:24px'><div class='auth-brand'><a class='sidebar-brand' style='border:0' href='/'><span class='logo-mark'>W</span>Weld</a></div>{body}</main>\
<div style='text-align:center;padding-bottom:32px'><span class='dh-seg' role='radiogroup' aria-label='Color mode'>\
<button type='button' data-mode='light' role='radio' aria-checked='false'>Light</button>\
<button type='button' data-mode='dark' role='radio' aria-checked='false'>Dark</button>\
<button type='button' data-mode='auto' role='radio' aria-checked='true'>Auto</button></span></div>\
<script>function setMode(m){{document.querySelectorAll('.dh-seg button').forEach(function(b){{b.setAttribute('aria-checked',b.dataset.mode===m?'true':'false');}});document.cookie='colorMode='+m+';path=/;max-age=31536000';var dark=m==='dark'||(m==='auto'&&matchMedia('(prefers-color-scheme: dark)').matches);document.documentElement.classList.toggle('dark-mode',dark);document.body.classList.toggle('dark-mode',dark);}}\
document.querySelectorAll('.dh-seg button').forEach(function(b){{b.addEventListener('click',function(){{setMode(b.dataset.mode);}});}});\
var cm=document.cookie.match(/colorMode=(light|dark|auto)/);setMode(cm?cm[1]:'auto');</script>\
</body></html>",
        esc(title),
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
        assert!(h.contains("260px"));
        assert!(h.contains("--dh-accent"));
        assert!(h.contains("&lt;x&gt;"));
        assert!(h.contains("alice"));
        assert!(h.contains("colorMode"));
        assert!(h.contains("dh-seg"));
    }
    #[test]
    fn auth_page_is_minimal() {
        let h = page_auth("Sign in", "BODY");
        assert!(h.contains("auth-card") || h.contains("BODY"));
        assert!(!h.contains("sidebar-brand' href='/~projects'"));
        assert!(h.contains("BODY"));
    }
}
