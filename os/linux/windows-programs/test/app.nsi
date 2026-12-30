; A small Windows program for the test.
Name "Teacup"
Caption "Teacup is open"
OutFile "Teacup.exe"
Icon "${NSISDIR}/Contrib/Graphics/Icons/modern-install-blue-full.ico"
RequestExecutionLevel user
Page instfiles
Section
  DetailPrint "Teacup works."
SectionEnd
