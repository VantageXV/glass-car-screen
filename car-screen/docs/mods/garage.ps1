# The example garage in PowerShell, which every Windows has:
#   powershell -ExecutionPolicy Bypass -File garage.ps1
# Turn on "Garage" in Settings > Apps and mods to see its page too. Ctrl+C ends it.
$houses = @(
    @{ id = 1; name = 'Ocean View'; price = 250000; owned = $true; open = $false; x = 60; y = 40 },
    @{ id = 2; name = 'Little Haiti flat'; price = 80000; owned = $false; open = $false; x = -90; y = 60 }
)
# On the map: a house that is owned lights up, and its garage has a button on the card.
function Get-Place($h) {
    if ($h.owned) { $note = if ($h.open) { 'Garage open' } else { 'Garage shut' }; $button = @{ id = 'door'; name = $(if ($h.open) { 'Close' } else { 'Open' }) } }
    else { $note = "For sale: `$$($h.price)"; $button = @{ id = 'buy'; name = 'Buy' } }
    @{ op = 'place'; id = "$($h.id)"; x = $h.x; y = $h.y; name = $h.name; note = $note; owned = $h.owned; big = $true; buttons = @($button) }
}
while ($true) {
    try {
        $link = New-Object System.Net.Sockets.TcpClient('127.0.0.1', 47818)
        $utf8 = New-Object System.Text.UTF8Encoding($false)
        $in = New-Object System.IO.StreamReader($link.GetStream(), $utf8)
        $out = New-Object System.IO.StreamWriter($link.GetStream(), $utf8)
        $out.NewLine = "`n"; $out.AutoFlush = $true
        $out.WriteLine((@{ hello = 'Garage'; id = 'example-garage'; icon = 'home'; color = '#2f7d5b' } | ConvertTo-Json -Compress))
        foreach ($h in $houses) { $out.WriteLine((Get-Place $h | ConvertTo-Json -Compress -Depth 6)) }
        while ($null -ne ($line = $in.ReadLine())) {
            Write-Host $line
            $m = $line | ConvertFrom-Json
            $pressed = if ($m.op -eq 'pressed') { $m.place } elseif ($m.op -eq 'told' -and $m.data.do) { $m.data.id } else { $null }
            foreach ($h in $houses) {
                if ("$($h.id)" -eq "$pressed") {
                    if ($h.owned) { $h.open = -not $h.open } else { $h.owned = $true }
                    $out.WriteLine((Get-Place $h | ConvertTo-Json -Compress -Depth 6))
                }
            }
            if ($pressed -or $m.data.want -eq 'houses') { $out.WriteLine((@{ op = 'tell'; data = @{ houses = $houses } } | ConvertTo-Json -Compress -Depth 6)) }
        }
    } catch { Write-Host "No car screen: $($_.Exception.Message)" }
    Start-Sleep -Seconds 3
}
