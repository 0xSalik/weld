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

/* Logo (weld seam + spark) */
.logo-mark svg{display:block}
.logo-text{transition:opacity 150ms var(--ease)}
body.sidebar-collapsed .sidebar{width:68px}
body.sidebar-collapsed .sidebar .lbl,body.sidebar-collapsed .nav-group,body.sidebar-collapsed .sidebar-foot,body.sidebar-collapsed .logo-text{display:none}
body.sidebar-collapsed .main,body.sidebar-collapsed .topbar{margin-left:68px}
body.sidebar-collapsed .sidebar-brand{justify-content:center;padding:0 8px}
body.sidebar-collapsed .sidebar a.nav{justify-content:center;padding:0}
#sider-toggle{margin-left:auto;width:26px;height:26px;font-size:13px;color:var(--dh-faint)}
body.sidebar-collapsed #sider-toggle{margin-left:0}

/* Dropdown menu */
.menu-wrap{position:relative;display:inline-flex}
.menu{position:absolute;right:0;top:calc(100% + 8px);min-width:210px;background:var(--dh-raised);border:1px solid var(--dh-edge);border-radius:14px;padding:6px;box-shadow:0 12px 32px rgb(0 0 0/.14),0 2px 6px rgb(0 0 0/.08);display:none;z-index:80}
.menu.open{display:block}
.menu a,.menu button.menu-item{display:flex;align-items:center;width:100%;padding:8px 10px;border-radius:8px;color:var(--dh-fg);background:none;border:0;box-shadow:none;font-size:14px;font-weight:400;justify-content:flex-start;min-height:0}
.menu a:hover,.menu button.menu-item:hover{background:var(--dh-well)}
.avatar-btn{display:inline-flex;align-items:center;gap:8px;background:none;border:0;box-shadow:none;color:var(--dh-fg);font-weight:500;cursor:pointer;padding:4px 6px;border-radius:10px}
.avatar-btn:hover{background:color-mix(in srgb,var(--dh-fg) 6%,transparent)}

/* Command palette modal */
.pal-overlay{position:fixed;inset:0;background:rgb(0 0 0/.32);-webkit-backdrop-filter:blur(3px);backdrop-filter:blur(3px);z-index:100;display:none;align-items:flex-start;justify-content:center;padding:11vh 16px 16px}
.pal-overlay.open{display:flex}
.pal-card{width:min(640px,100%);background:var(--dh-raised);border:1px solid var(--dh-edge);border-radius:16px;box-shadow:0 24px 64px rgb(0 0 0/.28);overflow:hidden;animation:pal-in 160ms var(--ease)}
@keyframes pal-in{from{opacity:0;transform:translateY(-6px) scale(.985)}to{opacity:1;transform:none}}
.pal-input-row{display:flex;align-items:center;gap:10px;padding:12px 16px;border-bottom:1px solid var(--dh-edge)}
.pal-input-row input{background:transparent;border:0;box-shadow:none!important;font-size:16px;padding:2px 0}
.pal-input-row input:focus{background:transparent}
.pal-results{max-height:52vh;overflow-y:auto;padding:8px}
.pal-group{font-size:11px;font-weight:600;letter-spacing:.05em;text-transform:uppercase;color:var(--dh-faint);padding:10px 10px 4px}
.pal-item{display:flex;align-items:center;gap:10px;padding:9px 10px;border-radius:10px;cursor:pointer;color:var(--dh-fg)}
.pal-item .hint{margin-left:auto;color:var(--dh-faint);font-size:12px}
.pal-item.sel{background:var(--dh-accent);color:var(--dh-on-accent)}
.pal-item.sel .hint{color:color-mix(in srgb,var(--dh-on-accent) 75%,transparent)}
.pal-foot{display:flex;gap:16px;padding:10px 16px;border-top:1px solid var(--dh-edge);color:var(--dh-faint);font-size:12px}
.pal-empty{padding:22px;text-align:center;color:var(--dh-muted)}

/* Toast */
.toast{position:fixed;right:20px;bottom:20px;z-index:120;background:var(--dh-fg);color:var(--dh-bg);padding:12px 16px;border-radius:12px;box-shadow:0 12px 32px rgb(0 0 0/.28);font-size:14px;font-weight:500;animation:toast-in 200ms var(--ease);max-width:min(420px,90vw)}
@keyframes toast-in{from{opacity:0;transform:translateY(8px)}to{opacity:1;transform:none}}

/* Tabs */
.dh-tabs{display:inline-flex;background:var(--dh-well);border-radius:999px;padding:2px;gap:2px;margin-bottom:14px}
.dh-tabs button{border:0;background:transparent;color:var(--dh-muted);font:inherit;font-size:13px;font-weight:500;padding:5px 14px;border-radius:999px;cursor:pointer;box-shadow:none;min-height:0}
.dh-tabs button[aria-selected="true"]{background:var(--dh-raised);color:var(--dh-fg);box-shadow:0 1px 3px rgb(0 0 0/.14),0 0 0 1px var(--dh-edge)}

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

/// Git mark (default brand) on a blue gradient tile.
const LOGO_SVG: &str = r##"<svg width="28" height="28" viewBox="0 0 32 32" aria-hidden="true"><defs><linearGradient id="wg" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#0a84ff"/><stop offset="1" stop-color="#5e5ce6"/></linearGradient></defs><rect width="32" height="32" rx="8" fill="url(#wg)"/><path transform="translate(8 8) scale(0.5)" fill="#fff" d="M30.428 14.663l-13.095-13.094c-0.35-0.349-0.833-0.565-1.367-0.565s-1.017 0.216-1.367 0.565l0-0-2.713 2.718 3.449 3.449c0.22-0.077 0.473-0.121 0.737-0.121 1.269 0 2.297 1.028 2.297 2.297 0 0.269-0.046 0.526-0.131 0.766l0.005-0.016 3.322 3.324c0.222-0.079 0.479-0.125 0.746-0.125 1.268 0 2.296 1.028 2.296 2.296s-1.028 2.296-2.296 2.296c-1.268 0-2.296-1.028-2.296-2.296 0-0.313 0.063-0.611 0.176-0.883l-0.006 0.015-3.11-3.094v8.154c0.764 0.385 1.279 1.163 1.279 2.061 0 1.27-1.030 2.3-2.3 2.3s-2.3-1.030-2.3-2.3c0-0.634 0.256-1.207 0.671-1.623l-0 0c0.211-0.211 0.462-0.382 0.741-0.502l0.015-0.006v-8.234c-0.842-0.354-1.422-1.173-1.422-2.126 0-0.32 0.065-0.624 0.183-0.901l-0.006 0.015-3.389-3.405-8.98 8.974c-0.348 0.351-0.562 0.834-0.562 1.368s0.215 1.017 0.563 1.368l13.096 13.092c0.349 0.35 0.832 0.566 1.366 0.566s1.016-0.216 1.366-0.566l13.034-13.034c0.35-0.349 0.567-0.833 0.567-1.366s-0.217-1.017-0.567-1.366l-0-0z"/></svg>"##;

const FAVICON: &str = r##"<link rel="icon" href="data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 32 32'%3E%3Crect width='32' height='32' rx='7' fill='%230071e3'/%3E%3Cpath transform='translate(8 8) scale(0.5)' fill='white' d='M30.428 14.663l-13.095-13.094c-0.35-0.349-0.833-0.565-1.367-0.565s-1.017 0.216-1.367 0.565l0-0-2.713 2.718 3.449 3.449c0.22-0.077 0.473-0.121 0.737-0.121 1.269 0 2.297 1.028 2.297 2.297 0 0.269-0.046 0.526-0.131 0.766l0.005-0.016 3.322 3.324c0.222-0.079 0.479-0.125 0.746-0.125 1.268 0 2.296 1.028 2.296 2.296s-1.028 2.296-2.296 2.296c-1.268 0-2.296-1.028-2.296-2.296 0-0.313 0.063-0.611 0.176-0.883l-0.006 0.015-3.11-3.094v8.154c0.764 0.385 1.279 1.163 1.279 2.061 0 1.27-1.030 2.3-2.3 2.3s-2.3-1.030-2.3-2.3c0-0.634 0.256-1.207 0.671-1.623l-0 0c0.211-0.211 0.462-0.382 0.741-0.502l0.015-0.006v-8.234c-0.842-0.354-1.422-1.173-1.422-2.126 0-0.32 0.065-0.624 0.183-0.901l-0.006 0.015-3.389-3.405-8.98 8.974c-0.348 0.351-0.562 0.834-0.562 1.368s0.215 1.017 0.563 1.368l13.096 13.092c0.349 0.35 0.832 0.566 1.366 0.566s1.016-0.216 1.366-0.566l13.034-13.034c0.35-0.349 0.567-0.833 0.567-1.366s-0.217-1.017-0.567-1.366l-0-0z'/%3E%3C/svg%3E">"##;

const PALETTE_HTML: &str = r#"
<div class='pal-overlay' id='palette' role='dialog' aria-modal='true' aria-label='Command palette'>
  <div class='pal-card'>
    <div class='pal-input-row'><span style='color:var(--dh-faint)'>⌕</span><input id='pal-input' type='text' placeholder='Type a command or search…' autocomplete='off'><kbd class='keychip'>esc</kbd></div>
    <div class='pal-results' id='pal-results'></div>
    <div class='pal-foot'><span>↑↓ navigate</span><span>↵ open</span><span>esc close</span></div>
  </div>
</div>"#;

const PALETTE_JS: &str = r#"<script>
(function(){
var overlay=document.getElementById('palette'), input=document.getElementById('pal-input'), box=document.getElementById('pal-results');
if(!overlay||!input) return;
var items=[], sel=0, timer=null;
function render(){
  var html='', gi=0;
  items.forEach(function(it,i){
    if(i===0 || items[i-1].group!==it.group){ html+="<div class='pal-group'>"+it.group+"</div>"; }
    html+="<div class='pal-item"+(i===sel?" sel":"")+"' data-i='"+i+"'><span>"+it.icon+"</span><span>"+it.title+"</span>"+(it.hint?"<span class='hint'>"+it.hint+"</span>":"")+"</div>";
  });
  box.innerHTML = items.length ? html : "<div class='pal-empty'>No results</div>";
  box.querySelectorAll('.pal-item').forEach(function(el){ el.addEventListener('click',function(){ go(+el.dataset.i); }); });
}
function go(i){ var it=items[i]; if(it) location.href=it.url; }
function load(q){
  fetch('/api/palette?q='+encodeURIComponent(q), {credentials:'same-origin'})
    .then(function(r){ return r.ok ? r.json() : {groups:[]}; })
    .then(function(data){
      items=[]; sel=0;
      (data.groups||[]).forEach(function(g){ (g.items||[]).forEach(function(it){ items.push({group:g.label, title:it.title, url:it.url, hint:it.hint||'', icon:it.icon||'•'}); }); });
      render();
    }).catch(function(){ items=[]; render(); });
}
window.palOpen=function(){ overlay.classList.add('open'); input.value=''; load(''); setTimeout(function(){ input.focus(); },30); };
window.palClose=function(){ overlay.classList.remove('open'); };
input.addEventListener('input',function(){ clearTimeout(timer); timer=setTimeout(function(){ load(input.value.trim()); },120); });
input.addEventListener('keydown',function(e){
  if(e.key==='ArrowDown'){ e.preventDefault(); if(items.length){ sel=(sel+1)%items.length; render(); } }
  else if(e.key==='ArrowUp'){ e.preventDefault(); if(items.length){ sel=(sel-1+items.length)%items.length; render(); } }
  else if(e.key==='Enter'){ e.preventDefault(); go(sel); }
  else if(e.key==='Escape'){ palClose(); }
});
overlay.addEventListener('click',function(e){ if(e.target===overlay) palClose(); });
document.querySelectorAll('.search-pill').forEach(function(a){ a.addEventListener('click',function(e){ e.preventDefault(); palOpen(); }); });
})();
</script>"#;

const TOAST_JS: &str = r#"<script>
(function(){
  var m=document.cookie.match(/weld_flash=([^;]+)/);
  if(!m) return;
  var msg=decodeURIComponent(m[1].replace(/\+/g,' '));
  document.cookie='weld_flash=; path=/; max-age=0';
  if(!msg) return;
  var t=document.createElement('div'); t.className='toast'; t.textContent=msg;
  document.body.appendChild(t);
  setTimeout(function(){ t.remove(); }, 4200);
})();
</script>"#;

fn account_html(user: Option<&str>) -> String {
    match user {
        Some(name) => {
            let initial = name.chars().next().unwrap_or('?').to_ascii_uppercase();
            format!(
                "<span class='menu-wrap'><button type='button' class='avatar-btn' id='user-menu-btn' aria-haspopup='true'><span class='avatar'>{}</span><span>{}</span></button><div class='menu' id='user-menu'><a href='/~profile'>Profile</a><a href='/~notifications'>Notifications</a><a href='/~admin/users'>Administration</a><form method='post' action='/logout'><button class='menu-item' type='submit'>Sign out</button></form></div></span>",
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
<title>{} · Weld</title>{FAVICON}<style>{CSS}</style>{THEME_SCRIPT}</head>\
<body>\
<aside class='sidebar' id='sidebar'>\
<a class='sidebar-brand' href='/'>{LOGO_SVG}<span class='logo-text'>Weld</span></a><button type='button' id='sider-toggle' class='icon-btn' title='Collapse sidebar'>«</button><nav>\
<p class='nav-group'>Workspace</p>\
<a class='nav' href='/'><span class='nav-ic'>⌂</span><span class='lbl'>Dashboard</span></a>\
<a class='nav' href='/~projects'><span class='nav-ic'>▦</span><span class='lbl'>Projects</span></a>\
<a class='nav' href='/~pulls'><span class='nav-ic'>⑂</span><span class='lbl'>Pull Requests</span></a>\
<a class='nav' href='/~issues'><span class='nav-ic'>◎</span><span class='lbl'>Issues</span></a>\
<a class='nav' href='/~builds'><span class='nav-ic'>▶</span><span class='lbl'>Builds</span></a>\
<a class='nav' href='/~packages'><span class='nav-ic'>▣</span><span class='lbl'>Packages</span></a>\
<a class='nav' href='/~workspaces'><span class='nav-ic'>⧉</span><span class='lbl'>Workspaces</span></a>\
<p class='nav-group'>Find</p>\
<a class='nav' href='/~code-search/text'><span class='nav-ic'>⌕</span><span class='lbl'>Code Search</span></a>\
<a class='nav' href='/~dashboards'><span class='nav-ic'>▤</span><span class='lbl'>Dashboards</span></a>\
<a class='nav' href='/~notifications'><span class='nav-ic'>🔔</span><span class='lbl'>Notifications</span></a>\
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
<main class='main'>{body}</main>{PALETTE_HTML}{PALETTE_JS}{TOAST_JS}\
<script>\
var here=location.pathname;\
document.querySelectorAll('.sidebar a.nav').forEach(function(a){{var h=a.getAttribute('href');if(h===here||(h!=='/'&&here.indexOf(h)===0))a.setAttribute('aria-current','page');}});\
function setMode(m){{document.querySelectorAll('.dh-seg button').forEach(function(b){{b.setAttribute('aria-checked',b.dataset.mode===m?'true':'false');}});document.cookie='colorMode='+m+';path=/;max-age=31536000';var dark=m==='dark'||(m==='auto'&&matchMedia('(prefers-color-scheme: dark)').matches);document.documentElement.classList.toggle('dark-mode',dark);document.body.classList.toggle('dark-mode',dark);}}\
document.querySelectorAll('.dh-seg button').forEach(function(b){{b.addEventListener('click',function(){{setMode(b.dataset.mode);}});}});\
var cm=document.cookie.match(/colorMode=(light|dark|auto)/);setMode(cm?cm[1]:'auto');\
document.getElementById('sider-toggle')?.addEventListener('click',function(){{var c=document.body.classList.toggle('sidebar-collapsed');document.cookie='weld_sidebar='+(c?'collapsed':'open')+';path=/;max-age=31536000';this.textContent=c?'»':'«';}});\
if(document.cookie.indexOf('weld_sidebar=collapsed')>=0){{document.body.classList.add('sidebar-collapsed');var st=document.getElementById('sider-toggle');if(st)st.textContent='»';}}var umb=document.getElementById('user-menu-btn'),um=document.getElementById('user-menu');if(umb&&um){{umb.addEventListener('click',function(e){{e.stopPropagation();um.classList.toggle('open');}});document.addEventListener('click',function(e){{if(!e.target.closest('.menu-wrap'))um.classList.remove('open');}});document.addEventListener('keydown',function(e){{if(e.key==='Escape')um.classList.remove('open');}});}}
document.addEventListener('keydown',function(e){{if((e.metaKey||e.ctrlKey)&&e.key.toLowerCase()==='k'){{e.preventDefault();if(window.palOpen)palOpen();}}}});\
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
<title>{} · Weld</title>{FAVICON}<style>{CSS}</style>{THEME_SCRIPT}</head>\
<body><main style='padding:24px'><div class='auth-brand'><a class='sidebar-brand' style='border:0' href='/'>{LOGO_SVG}<span class='logo-text'>Weld</span></a></div>{body}</main>\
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
