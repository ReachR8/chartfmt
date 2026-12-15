param([string]$Cache = "$PSScriptRoot/../target/bench", [switch]$Offline)
$ErrorActionPreference='Stop'
$PSNativeCommandUseErrorActionPreference=$false
$exe=Join-Path $PSScriptRoot '../target/release/chartfmt'
$charts=Get-Content "$PSScriptRoot/charts.json" -Raw | ConvertFrom-Json
$rows=foreach($chart in $charts){
    $dir=Join-Path $Cache $chart.id
    if(!(Test-Path $dir) -and !$Offline){
        New-Item -ItemType Directory -Path $dir -Force | Out-Null
        git init --quiet $dir
        git -C $dir remote add origin "https://github.com/$($chart.repo).git"
        git -C $dir fetch --depth 1 --filter=blob:none origin $chart.sha
        if($LASTEXITCODE){throw "Fetch failed for $dir"}
        git -C $dir sparse-checkout set $chart.path
        git -C $dir checkout --quiet --detach FETCH_HEAD
    }
    if(!$Offline -and !(Test-Path (Join-Path $dir $chart.path))){git -C $dir sparse-checkout add $chart.path}
    if((git -C $dir rev-parse HEAD) -ne $chart.sha){throw "Wrong revision in $dir"}
    $root=Join-Path $dir $chart.path
    if(!(Test-Path "$root/Chart.yaml")){throw "Missing chart $root"}
    if(git -C $dir status --porcelain -- $chart.path){throw "Modified chart $root"}
    $files=Get-ChildItem $root -File -Recurse | Where-Object Extension -In '.yaml','.yml','.tpl','.gotmpl' | Sort-Object FullName
    for($i=0;$i -lt $files.Count;$i+=50){
        $batch=$files[$i..([Math]::Min($files.Count-1,$i+49))]
        $timer=[Diagnostics.Stopwatch]::StartNew()
        $data=& $exe --check --json @($batch.FullName) | ConvertFrom-Json
        $timer.Stop()
        if($data.files.Count -ne $batch.Count -or $data.summary.failed){throw "Incomplete benchmark $root"}
        foreach($item in $data.files){
            $path=[IO.Path]::GetRelativePath($root,$item.path).Replace('\','/')
            $group=if($path -match '\.(tpl|gotmpl)$'){'helper'}elseif($path.StartsWith('templates/')){'template'}else{'yaml'}
            [pscustomobject]@{chart=(Split-Path $root -Leaf);path=$path;group=$group;status=$item.status;changed=$item.changed;reason=$item.reason;line=$item.line;added=[bool]$chart.added;baseline=($chart.baseline -and $path.EndsWith('.yaml'));ms=($timer.Elapsed.TotalMilliseconds/$batch.Count)}
        }
    }
}
foreach($set in 'baseline','original8','all'){
    $subset=if($set -eq 'baseline'){$rows | Where-Object baseline}elseif($set -eq "original8"){$rows | Where-Object {!$_.added}}else{$rows}
    foreach($group in 'template','yaml','helper','total'){
        $items=if($group -eq 'total'){$subset}else{$subset | Where-Object group -eq $group}
        $full=@($items | Where-Object status -In 'clean','changed').Count
        $partial=@($items | Where-Object status -eq 'partial').Count
        "$set $group full=$full partial=$partial skipped=$($items.Count-$full-$partial) total=$($items.Count)"
    }
}
"Original eight CLI time (ms) $([math]::Round(($rows | Where-Object {!$_.added} | Measure-Object ms -Sum).Sum))"
"CLI time (ms) $([math]::Round(($rows | Measure-Object ms -Sum).Sum))"
$rows | Where-Object reason | Group-Object reason | Sort-Object Count -Descending | Select-Object -First 10 Count,Name
$rows | ConvertTo-Json -Depth 4 | Set-Content "$Cache/results.json" -Encoding utf8
