# Tests the summary that run-wack.ps1 makes of appcert's XML report (REPORT/REQUIREMENTS/REQUIREMENT/TEST/RESULT/MESSAGES),
# on a small made-up one. CI runs it before the kit.
$ErrorActionPreference = 'Stop'
$folder = Join-Path ([System.IO.Path]::GetTempPath()) "bale-wack-test-$([guid]::NewGuid())"
New-Item -ItemType Directory $folder | Out-Null
try {
    Set-Content (Join-Path $folder 'wack-report.xml') -Value ('<?xml version="1.0" encoding="utf-8"?><REPORT OVERALL_RESULT="FAIL"><REQUIREMENTS>' +
        '<REQUIREMENT NUMBER="1" TITLE="Package compliance"><TEST INDEX="1" NAME="Package sanity"><RESULT><![CDATA[PASS]]></RESULT><MESSAGES /></TEST>' +
        '<TEST INDEX="2" NAME="Supported API"><RESULT><![CDATA[FAIL]]></RESULT><MESSAGES><MESSAGE TEXT="API Foo in bar.dll is not supported" /></MESSAGES></TEST>' +
        '<TEST INDEX="3" NAME="Debug configuration"><RESULT><![CDATA[NOT RUN]]></RESULT><MESSAGES /></TEST></REQUIREMENT></REQUIREMENTS></REPORT>')
    $summary = & "$PSScriptRoot/run-wack.ps1" -ReportDirectory $folder -SummaryOnly
    if (($summary -join "`n") -cne "WACK: overall FAIL; 3 tests, 1 not passed (appcert exit none)`n  FAIL: Supported API`n    API Foo in bar.dll is not supported") {
        throw "Unexpected WACK summary: $($summary -join ' | ')"
    }
    Write-Output 'WACK summary: PASS'
}
finally { Remove-Item $folder -Recurse -Force }
