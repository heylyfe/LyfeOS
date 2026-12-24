# The 90 tweaks of MeroSys, judged

On 2026-12-24 Marie asked to take over every tweak of [MeroSys](https://github.com/PIayer001/MeroSys) 2.4.0 that really helps. This is the whole list. The names are MeroSys's; the changes and the code are our own, because its scripts are closed and come from its server.

"No measured gain found" means that neither MeroSys nor the pages we read show one. Settings, Tweaks, **Did a change help my game?** measures any of them on the real PC.

## Built now (15)

In Settings, on the page Tweaks. What is about AI, tips and searches is under Privacy. Each can be switched back.

| MeroSys calls it | |
| --- | --- |
| Power Plan | "Power mode of Windows": Saving, Balanced or Fastest. Microsoft's own setting, not a plan from the internet |
| CPU Maximum Performance Preference | The same "Power mode of Windows" |
| Disable NIC Power Saving | "The network cable saves power" (Energy Efficient Ethernet) |
| Disable Hybrid Sleep | "Keep a copy of my work when the PC sleeps" |
| Keep USB, PCI & Network Devices Awake | "USB devices may sleep" and "Graphics card and SSD save power" |
| Disable Device Power Saving | The USB part, in "USB devices may sleep". The rest of it is placebo |
| Power Latency Tuning | The fast startup part, in "Start faster after a shutdown". The rest of it is placebo |
| Force DirectFlip | "Less delay for games in a window", the switch Microsoft made for this |
| HAGS Tweak | PC check-up shows whether it is on and opens Windows' page. It is not forced on, because most games run the same |
| Disable Recall & AI Data Analysis | "AI that looks at my screen" |
| Disable Click to Do | "AI that looks at my screen" |
| Disable AI Features in Paint | "AI in Paint" |
| Disable Help Feedback & Online Tips | "Tips from the internet in Windows Settings" |
| Disable Remote Assistance | "Invitations to control this PC" |
| Local-Only Start Search | Web results were already ours. New: "Remember what I search for" |

## LyfeOS already had it (15)

| MeroSys calls it | |
| --- | --- |
| Mouse & Keyboard Tweaks | Pointer acceleration and key repeat are in Mouse and keyboard. Bigger queues are placebo |
| Disable Windows Copilot | Copilot can be removed in Apps |
| Disable Inking & Typing Personalization | Privacy, "Samples of what I type" and "Learn my words and handwriting" |
| Disable Ads & Suggested Content | Privacy, "Adverts in Windows" |
| Disable Feedback Requests | Part of "Usage data" |
| Disable Diagnostic Data | Privacy, "Usage data" |
| Disable Network Telemetry | Privacy, "Usage data" stops the service that sends it |
| Disable Compatibility Telemetry | Nothing is sent while "Usage data" is off. The compatibility helper stays, since old programs need it |
| Never Sleep Automatically | "PC sleeps after", Never |
| Disable Game DVR & Background Recording | "Record in the background while I play" |
| Disable Notification Banners | "Silent while you play a game" |
| Disable Transparency Effects | "See-through taskbar and menus" |
| Disable Background Apps | "Store apps run in the background" |
| Disable Storage Sense | The button Storage opens Windows' own switch |
| Enable Hibernation | Windows already does this. "Start faster after a shutdown" is its switch |

## Left out: no real gain (24)

| MeroSys calls it | |
| --- | --- |
| Gaming Network QoS Priority | Home routers and internet providers ignore the mark |
| Fullscreen Exclusive Mode | An old way around for old games. Windows 11 shows full-screen games the fast way by itself |
| Gaming Responsiveness | Windows already favours the game. The longer driver time-out only makes a freeze last longer |
| USB Latency Tweaks | No measured gain found |
| Low-Latency Socket Tweaks | No measured gain found |
| TCP/IP Optimization | No measured gain found, and Windows tunes this itself |
| Memory Management | No measured gain found |
| RAM Optimization | Against the rules (RAM cleaner). Windows gives unused memory back by itself |
| Foreground Priority Scheduling | Windows on a desktop PC does this already |
| Disable Network & GPU Usage Tracking | Breaks the Data usage page for no speed |
| Disable Boot Diagnostic Loggers | Tiny, and problems get harder to find |
| Disable Power Usage Telemetry | Tiny, and empties the battery list |
| Disable Energy Estimation | Too small to notice |
| Disable WMI Event Logging | Too small to notice |
| Disable Sleep Study | Does nothing while the PC is in use |
| Disable Prefetcher | Makes apps open slower or the same |
| Disable Network Map Discovery (LLTD) | Too small to notice |
| Allow Non-System Fonts | Windows does not block those fonts unless a company turned that on |
| Icons Instead of Thumbnails | A picture-less folder view is a taste, not speed, on an SSD |
| Keep Thumbnail Cache | Only matters after a disk clean-up |
| Skip First Sign-In Animation | Hides the film but the setting up behind it takes as long |
| Disable Serial (COM) Ports | An unused port costs nothing |
| Disable Microsoft MIDI Synth | An unused synth costs nothing |
| Disable Remote Desktop Device Redirection | Unused, it costs nothing |

## Left out: breaks something or lowers protection (33)

| MeroSys calls it | |
| --- | --- |
| Disable VBS (Virtualization-Based Security) | Can give some FPS, but takes away a protection of Windows |
| Disable Kernel Mitigations | Takes away processor protections |
| Disable Windows Defender | Turns Defender off |
| Remove Windows Defender completely | Deletes Defender, no way back |
| Disable SmartScreen (Edge + Store) | Takes away the warning for unknown downloads |
| Disable SmartScreen | The same |
| Lock SmartScreen Off (Policy) | The same |
| Remove Hyper-V | Breaks WSL, Docker and Windows Sandbox |
| AMD Advanced Tweak | It does not say what it changes: the script comes from its server |
| Gaming Memory Large Pages | MeroSys itself warns that Warzone may not start |
| Disable Connected Standby | For laptops, and can stop sleep from working |
| Disable Modern Standby (S0) | The same |
| Bufferbloat Killer | Turning auto-tuning off makes downloads slower. A router setting fixes this properly |
| BCDEdit Tweaks | A wrong value can stop Windows from starting |
| Disable Windows Firewall | Takes away the firewall |
| Disable Security Mitigations | Says itself that it breaks security |
| Disable Error Reporting | Crash reports help to find a fault. They stay on purpose |
| Disable Telemetry Scheduled Tasks | Also stops disk checks and the clean-up of old updates |
| Disable Power Throttling | Only speeds up what runs behind the game |
| Use Classic Memory Heap | Takes away memory safety checks |
| Disable Audio Idle Timeout | Driver values that differ for each sound card. Only worth it for a sound that starts too late |
| Disable Audio Power Saving | The same |
| Keep Audio Devices Fully Powered | The same |
| Auto-Close Frozen Apps | Loses unsaved work |
| Disable VPN Services | Breaks VPN apps |
| Disable Address Space Randomization (ASLR) | Takes away a main protection against attacks |
| Disable SEHOP Exploit Protection | The same |
| Block Windows Update | Stops security updates |
| Stop Automatic Driver Updates | Helps when Windows replaces a Radeon driver, but our rule says to leave Windows Update and drivers alone. Marie can decide otherwise |
| Disable Bluetooth Services | Breaks Bluetooth |
| Disable Xbox Services | Breaks Game Pass and Xbox sign-in |
| Disable Printing Services | Breaks printing |
| Disable HPET Device | Some anti-cheats need it |

## Left out: NVIDIA only (3)

This PC has a Radeon.

| MeroSys calls it | |
| --- | --- |
| Nvidia Advanced Tweak | Another make of card |
| Disable Nvidia Telemetry | Another make of card |
| HAGS Tweak | Another make of card |

## Not tweaks, but also taken as ideas

- Crash and hardware error check, from its crash history. Ours stays on the PC.
- Radeon driver age, from its driver page.
- The before and after test. MeroSys does not have one.

Its 22 BIOS settings are not ours to write: that needs two drivers that are on the LOLDrivers list of vulnerable drivers. Of its 85 apps to remove, `extras.rs` has the ones that are safe.
