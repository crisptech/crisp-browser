# Checks element hiding and "Block ads on this site": rules for every site and for one, both kinds of exception, a frame
# from another site, an element added later, elements that change, and the switch in the Menu, also after a restart.
# The sites are news.localhost, calm.localhost ... on this PC (serve.js), the filter list is written here.
#   powershell -File trial\quiet.ps1 -Script trial\hide-shell.ps1
# About 30 seconds. -Exe tests another crisp.exe (a baseline: up to 0.27.0 nothing is hidden).
param([string]$Exe)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'shell-lib.ps1')
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class MenuTick {
  [DllImport("user32.dll")] static extern uint GetMenuState(IntPtr m, uint i, uint flags);
  // "ticked", "plain", "gray" or "missing" for a menu entry.
  public static string Of(IntPtr menu, int id) {
    uint s = GetMenuState(menu, (uint)id, 0);
    return s == 0xFFFFFFFF ? "missing" : (s & 3) != 0 ? "gray" : (s & 8) != 0 ? "ticked" : "plain";
  }
}
'@
if (-not $Exe) { $Exe = Join-Path (Split-Path $PSScriptRoot -Parent) 'target\release\crisp.exe' }
$profile = Join-Path $PSScriptRoot "profiles\hide-$(Get-Date -Format yyyyMMddHHmmss)-$PID"
$www = "$profile\www"; New-Item -ItemType Directory -Force $www | Out-Null
$utf8 = New-Object Text.UTF8Encoding $false

[IO.File]::WriteAllText("$profile\list.txt", @'
! Crisp hiding test list
/tracker.js
##.general
##.broken[
##.excepted
##a[href^="https://ads.test/"]
##a[href^="https://ads.one/"]
##a[href^="https://ads.two/"]
###slot
##.box:has(> .label)
news.localhost#@#.excepted
news.localhost##.mine
shop.localhost,other.localhost##.theirs
news.*##.ending
@@||calm.localhost^$generichide
calm.localhost##.mine
'@, $utf8)
$parts = @'
<p class="story">story</p><p class="general">general</p><p class="excepted">excepted</p><p class="mine">mine</p><p class="theirs">theirs</p>
<p class="ending">ending</p><p><a class="link" href="https://ads.test/x">link</a></p><div class="box"><span class="label">box</span></div>
'@
$look = @'
const names = ['story', 'general', 'excepted', 'mine', 'theirs', 'ending', 'link', 'box', 'later'];
const seen = () => names.filter(n => [...document.getElementsByClassName(n)].some(e => e.offsetHeight > 0)).join(' ');
'@
[IO.File]::WriteAllText("$www\frame.html", "<!doctype html><meta charset=utf-8>$parts<script>$look onload = () => setTimeout(() => parent.postMessage(seen(), '*'), 200)</script>", $utf8)
[IO.File]::WriteAllText("$www\tracker.js", 'window.tracked = 1', $utf8)
[IO.File]::WriteAllText("$www\page.html", @"
<!doctype html><meta charset=utf-8><title>waiting</title>$parts
<script>$look
  let frame = '';
  onmessage = e => { frame = e.data; };
  onload = () => {
    // One element that appears only now, with its class set after it is on the page.
    const p = document.body.appendChild(document.createElement('p')); p.textContent = 'later'; p.classList.add('later');
    setTimeout(() => p.classList.add('general'), 100);
    const timer = setInterval(() => { if (frame) { clearInterval(timer); setTimeout(() => {
      document.title = 'page: ' + seen() + ' | frame: ' + frame + ' | tracker ' + (window.tracked ? 'loaded' : 'blocked') + ' ' + (location.search || ''); }, 300); } }, 50);
  };
</script><script src="tracker.js"></script>
<script>document.write('<iframe width=300 height=300 src="http://shop.localhost:' + location.port + '/frame.html"></iframe>')</script>
"@, $utf8)
# What changes after it was drawn. The page's own styles use the same class and id, and count on what follows them.
[IO.File]::WriteAllText("$www\change.html", @'
<!doctype html><meta charset=utf-8><title>waiting</title>
<style>.general { color: red } .general + p { margin-left: 33px } #slot + p { margin-left: 44px }</style>
<p id=a>a</p><p id=b>b</p><p><a id=l href="https://news.test/">l</a></p><p><a id=near href="https://ads.three/">near</a></p><div id=host></div>
<script>
const id = n => document.getElementById(n), shown = e => e.offsetHeight > 0 ? 'shown' : 'hidden', after = e => getComputedStyle(e.nextElementSibling).marginLeft;
onload = async () => {
  const a = id('a'), l = id('l'), out = [], say = (n, ...v) => out.push(n + ' ' + v.join(' '));
  id('host').attachShadow({ mode: 'open' }).innerHTML = '<style>.general { color: blue }</style><p>s</p>'; const s = id('host').shadowRoot.querySelector('p');
  say('start', shown(a), after(a), shown(l), shown(s), shown(id('near')));
  a.className = 'general'; s.className = 'general'; l.href = 'https://ads.two/x'; say('class', shown(a), after(a), shown(l), shown(s));
  a.className = ''; s.className = ''; l.href = 'https://news.test/'; say('back', shown(a), after(a), shown(l), shown(s));
  a.id = 'slot'; say('id', shown(a), after(a)); a.id = 'a'; say('back', shown(a), after(a));
  for (let i = 0; i < 3; i++) {
    const f = document.createElement('iframe'); f.src = 'small.html?' + i; await new Promise(r => { f.onload = r; document.body.append(f); });
    const d = f.contentDocument, x = d.getElementById('x'); let v = shown(x); x.className = 'general'; v += ' ' + shown(x); say('frame', v, shown(d.querySelector('.general')));
  }
  document.title = 'change: ' + out.join(', ');
};
</script>
'@, $utf8)
[IO.File]::WriteAllText("$www\small.html", '<!doctype html><title>small</title><p id=x>x</p><p class=general>g</p>', $utf8)
$server = Start-Node 'serve.js' "`"$www`""
$port = [int]$server.StandardOutput.ReadLine()
$script:round = 0
$all = 'story general excepted mine theirs ending link box later'

# Opens the page on a site and gives what it reports.
function Look($site) {
  $script:round++; $q = "?$script:round"
  foreach ($try in 1, 2) { Go "http://$site.localhost:$port/page.html$q"; if (Wait { (Title) -like "page:*$q - Crisp" } 8) { break } }
  (Title) -replace " $([regex]::Escape($q)) - Crisp$", ''
}
function Part($said, $name) { if ($said -match "(?:^|\| )$($name): ([^|]*?)(?: \||$)") { $Matches[1].Trim() } else { "nothing ($said)" } }
function Tick {
  Command 108; $m = Window '#32768' $null 5
  if ($m -eq [IntPtr]::Zero) { return 'no menu' }
  $s = [MenuTick]::Of([IntPtr][U]::Send($m, 0x01E1, 0, 0), 153); Key $m 0x1B; Wait { [U]::Top($script:main, '#32768', $null) -eq [IntPtr]::Zero } 5 | Out-Null; $s
}
# Presses the entry and gives what the page says once it has loaded again.
function Switch-Ads($until) { Command 153; Wait { (Title) -match $until } 10 | Out-Null; (Title) -replace ' \?\d+ - Crisp$', '' }
function Started { $f = "$profile\Crisp\ContentRules\last-start.txt"; Wait { Test-Path $f } 20 | Out-Null; Start-Sleep -Milliseconds 100; [IO.File]::ReadAllText($f).Trim() }

try {
  $script:filters = "$profile\list.txt"
  Start-Crisp $Exe 'about:blank' $profile; $first = Started; $empty = Tick
  $news = Look 'news'; $page = Part $news 'page'; $frame = Part $news 'frame'
  Check 'hides what the rules for every site name' ($page -notmatch 'general|link|box' -and $page -match 'story') "seen: $page"
  Check 'hides it as well when it comes later' ($page -notmatch 'later' -and $page -match 'story') "seen: $page"
  Check 'a rule for one site works there' ($page -notmatch 'mine|ending' -and $page -match 'story') "seen: $page"
  Check 'a rule for another site does not' ($page -match 'theirs') "seen: $page"
  Check 'an exception for one rule' ($page -match 'excepted') "seen: $page"
  Check 'hides in a frame from another site' ($frame -notmatch 'general|link|box' -and $frame -match 'story') "seen: $frame"
  Shot $main 'hide-shell-on'
  $status = Note; Check 'the status bar counts the rules' ($status -match 'Blocking 1 rules, hiding 13') "'$status'"
  Check 'requests are still blocked' ($news -match 'tracker blocked') ''

  Go "http://news.localhost:$port/change.html"; Wait { (Title) -like 'change:*' } 10 | Out-Null; $said = (Title) -replace ' - Crisp$', ''
  $want = 'change: start shown 0px shown shown shown, class hidden 33px hidden hidden, back shown 0px shown shown, id hidden 44px, back shown 0px' + (', frame shown hidden hidden' * 3)
  Check 'follows a class, an id and a link that change, also in shadow trees and new frames' ($said -eq $want) $said

  $calm = Look 'calm'; $page = Part $calm 'page'
  Check 'a site where the general rules must stay off' ($page -match 'general' -and $page -match 'link' -and $page -match 'later' -and $page -notmatch 'mine' -and $calm -match 'tracker blocked') "seen: $page"
  $other = Look 'other'; $page = Part $other 'page'
  Check 'another site gets its own rules' ($page -eq 'story mine ending') "seen: $page"

  $news = Look 'news'; $before = Tick
  Check 'the Menu has "Block ads on this site"' ($before -eq 'ticked' -and $empty -eq 'gray') "on the page: $before, in an empty tab: $empty"
  $open = Switch-Ads 'tracker loaded'
  Check 'without the tick the page gets everything' ((Part $open 'page') -eq $all -and (Part $open 'frame') -eq ($all -replace ' later') -and $open -match 'tracker loaded') $open
  Shot $main 'hide-shell-off'
  $status = Note; $now = Tick
  Check 'and Crisp says so' ($now -eq 'plain' -and $status -match 'Ads allowed on this site') "menu: $now; '$status'"
  $other = Look 'other'
  Check 'other sites are still blocked' ((Part $other 'page') -eq 'story mine ending' -and $other -match 'tracker blocked') $other

  [U]::PostMessage($main, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null; $p.WaitForExit(15000) | Out-Null
  Remove-Item -LiteralPath "$profile\Crisp\ContentRules\last-start.txt"
  Start-Crisp $Exe 'about:blank' $profile; $second = Started
  $open = Look 'news'
  Check 'the choice is still there after a restart' ((Part $open 'page') -eq $all -and (Tick) -eq 'plain') $open
  $news = Switch-Ads 'tracker blocked'
  Check 'with the tick back everything is hidden again' ((Part $news 'page') -eq 'story excepted theirs' -and $news -match 'tracker blocked') $news
  Check 'a second start takes the compiled lists' ($second -match '^(\d+) ms: Blocking 1 rules, hiding 13' -and [int]$Matches[1] -lt 1000) "first '$first', second '$second'"
} finally {
  Stop-All $server
}
$ok = @($results.Values | Where-Object { $_ }).Count
"$ok of $($results.Count) checks passed"
