# Makes the Spotify developer app the car radio's library needs, as far as a script may: in the browser
# you are logged in to Spotify with, it opens Spotify's developer dashboard, fills in the "Create app"
# form (name, description, redirect address) and waits. Ticking "I understand and agree with Spotify's
# Developer Terms" and pressing Save stay yours: that agreement is between you and Spotify. Once the app
# is there, the script reads its Client ID off the page and writes it to -Out, where the plugin finds it
# and starts the login. An app of that name you already have is used instead of making another.
#
#   powershell -ExecutionPolicy Bypass -File connect-app.ps1 -Out <folder>\client_id.txt [-Minutes 15]
#
# It reads pages of developer.spotify.com only, through Windows' UI Automation (Chrome, Edge, Brave,
# Opera); no password, cookie or client secret is touched, and nothing is sent anywhere. In another
# browser it changes nothing: make the app by hand as the README says.
param([Parameter(Mandatory = $true)][string]$Out, [int]$Minutes = 15, [string]$AppName = 'GTA VI car radio', [switch]$NoOpen)
$Redirect = 'http://127.0.0.1:5588/login'
$AboutText = 'Lists my own playlists, podcasts and albums on the car radio of my game. Personal use.'
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
$auto = [System.Windows.Automation.AutomationElement]
$tree = [System.Windows.Automation.TreeScope]
$kind = [System.Windows.Automation.ControlType]
function Say($text) { Write-Output ((Get-Date -Format 'HH:mm:ss') + ' ' + $text) }
function All($from, $type) { $from.FindAll($tree::Descendants, (New-Object System.Windows.Automation.PropertyCondition($auto::ControlTypeProperty, $type))) }
function Named($from, $type, $like) { foreach ($one in (All $from $type)) { if ($one.Current.Name -match $like) { return $one } }; $null }
function Value($edit) { try { $edit.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).Current.Value } catch { '' } }
function Press($element) { try { $element.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke(); $true } catch { $false } }
# The dashboard's page in front in some browser window, if there is one: told by its address, so that no
# other page is ever read. $script:where is that address.
function Dashboard {
    foreach ($class in 'Chrome_WidgetWin_1', 'MozillaWindowClass') {
        foreach ($window in $auto::RootElement.FindAll($tree::Children, (New-Object System.Windows.Automation.PropertyCondition($auto::ClassNameProperty, $class)))) {
            if (-not $window.Current.Name) { continue }
            $page = $window.FindFirst($tree::Descendants, (New-Object System.Windows.Automation.PropertyCondition($auto::ControlTypeProperty, $kind::Document)))
            if (-not $page) { continue }
            $script:where = Value $page
            if ($script:where -match '^https://developer\.spotify\.com/dashboard') { return $page }
        }
    }
    $null
}

if (-not $NoOpen) { Start-Process 'https://developer.spotify.com/dashboard' }
Say 'waiting for the developer dashboard in your browser (log in to Spotify there if it asks)'
$until = (Get-Date).AddMinutes($Minutes)
$said = ''
$opened = $false
$sentToCreate = $false
while ((Get-Date) -lt $until) {
    Start-Sleep -Milliseconds 1200
    try {
        $page = Dashboard
        if (-not $page) { continue }
        $title = $page.Current.Name
        if ($title -match '^Create app') {
            $name = Named $page $kind::Edit '^App name'
            if (-not $name -or (Value $name)) {
                if ($said -ne 'filled') { $said = 'filled'; Say 'the form is filled in: tick the box about Spotify''s Developer Terms and press Save' }
                continue
            }
            $name.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).SetValue($AppName)
            $describe = Named $page $kind::Edit '^App description'
            if ($describe) { $describe.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).SetValue($AboutText) }
            $address = Named $page $kind::Edit '^Redirect URI'
            if ($address) {
                $address.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).SetValue($Redirect)
                Start-Sleep -Milliseconds 500
                $add = Named $page $kind::Button '^Add redirect URI'
                if ($add) { Press $add | Out-Null }
            }
            Say 'filled in the name, the description and the redirect address'
        }
        elseif ($title -match ('^' + [regex]::Escape($AppName))) {
            # The app's own page: its Client ID is in the page's address, and shown under "Client ID".
            # The client secret beside it is hidden by the page and is never opened.
            $id = ''
            if ($script:where -match '/dashboard/([0-9a-f]{32})') { $id = $Matches[1] }
            else {
                $shown = Named $page $kind::Group '^Client ID value'
                if ($shown) { foreach ($text in (All $shown $kind::Text)) { if ($text.Current.Name -match '^[0-9a-f]{32}$') { $id = $text.Current.Name } } }
            }
            if ($id) {
                $folder = Split-Path -Parent $Out
                if ($folder -and -not (Test-Path $folder)) { New-Item -ItemType Directory -Path $folder | Out-Null }
                [System.IO.File]::WriteAllText($Out, $id)
                Say ('the Client ID is read and kept in ' + $Out)
                exit 0
            }
        }
        elseif ($title -match '^Dashboard') {
            $mine = Named $page $kind::Hyperlink ('^' + [regex]::Escape($AppName))
            if ($mine) {
                if (-not $opened) { $opened = Press $mine; Say 'you have the app already: opened it' }
            }
            elseif (-not $sentToCreate) {
                $create = Named $page $kind::Hyperlink '^Create app'
                if (-not $create) { $create = Named $page $kind::Button '^Create app' }
                if ($create) { $sentToCreate = Press $create; Say 'opened the form for a new app' }
            }
        }
    }
    catch { }
}
Say 'gave up waiting: make the app by hand as the README says'
exit 1
