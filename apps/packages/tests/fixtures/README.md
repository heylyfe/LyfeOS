# WinGet output fixtures

These UTF-8 text files are transcriptions of recorded output in the `microsoft/winget-cli` documentation at commit `3cd30920bb9b603bf350f92ec8578a9be9d68543`. Shell prompts are retained where present. Column spacing and installer indentation are normalized so the text fixtures preserve the table and section structure; search results are an excerpt. No upstream source code is copied.

| Fixture | Recorded source | Adjustment |
|---|---|---|
| `winget/list.txt` | [List update screenshot](https://github.com/microsoft/winget-cli/blob/3cd30920bb9b603bf350f92ec8578a9be9d68543/doc/windows/package-manager/winget/images/list-update.png) | Column whitespace normalized |
| `winget/search.txt` | [Search screenshot](https://github.com/microsoft/winget-cli/blob/3cd30920bb9b603bf350f92ec8578a9be9d68543/doc/windows/package-manager/winget/images/search.png) | Three rows retained; column whitespace normalized |
| `winget/show.txt` | [Show screenshot](https://github.com/microsoft/winget-cli/blob/3cd30920bb9b603bf350f92ec8578a9be9d68543/doc/windows/package-manager/winget/images/show.png) | Installer indentation normalized |
| `winget/install.txt` | [Install screenshot](https://github.com/microsoft/winget-cli/blob/3cd30920bb9b603bf350f92ec8578a9be9d68543/doc/windows/package-manager/winget/images/install.png) | Shell prompt removed |
| `winget/uninstall.txt` | [Uninstall execution screenshot](https://github.com/microsoft/winget-cli/blob/3cd30920bb9b603bf350f92ec8578a9be9d68543/doc/windows/package-manager/winget/images/uninstall-execute.png) | Shell prompt removed |
| `winget/empty.txt` | [`NoPackageFound` resource](https://github.com/microsoft/winget-cli/blob/3cd30920bb9b603bf350f92ec8578a9be9d68543/src/AppInstallerCLIPackage/Shared/Strings/en-us/winget.resw) | Resource value copied |

The install and uninstall success markers were checked against `InstallFlowInstallSuccess` and `UninstallFlowUninstallSuccess` in the same [resource file](https://github.com/microsoft/winget-cli/blob/3cd30920bb9b603bf350f92ec8578a9be9d68543/src/AppInstallerCLIPackage/Shared/Strings/en-us/winget.resw). Dependency parsing tests use synthetic inline package data following the [upstream show-dependencies format](https://github.com/microsoft/winget-cli/blob/3cd30920bb9b603bf350f92ec8578a9be9d68543/doc/specs/%231012%20-%20Show%20dependencies.md); that synthetic data is not represented as a recording.

The upstream repository is [MIT licensed](https://github.com/microsoft/winget-cli/blob/3cd30920bb9b603bf350f92ec8578a9be9d68543/LICENSE). Package names, logos, and metadata remain the property of their respective owners.

## Update-flow fixture

`updates.txt` is synthetic pipe-delimited test data, not a WinGet recording. Its columns are package ID, name, publisher, source, current version, available version, and optional pin version. It covers major-version, pinned, unknown-publisher, unknown-current, stable, and already-current cases for the fake-source update tests.
