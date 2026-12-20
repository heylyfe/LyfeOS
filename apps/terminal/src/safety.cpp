#include "terminal/safety.h"

#include <regex>

namespace terminal {
namespace {

struct Rule {
    const char* id;
    RiskLevel level;
    const char* message;
    std::vector<const char*> patterns;
};

// One clause = text up to the next pipe or command separator.
#define CLAUSE "[^|;&\\n]*"

const std::vector<Rule>& rules()
{
    static const std::vector<Rule> value{
        { "recursive_delete", RiskLevel::danger, "Deletes files and folders recursively.",
            { "\\brm\\b" CLAUSE "\\s-(-recursive\\b|[a-z]*r)",
                "\\b(remove-item|ri|del|erase|rmdir|rd)\\b" CLAUSE "(\\s-recurse\\b|\\s/s\\b)" } },
        { "format_disk", RiskLevel::danger, "Formats or wipes a disk or partition.",
            { "\\bformat(\\.com)?\\s+[a-z]:", "\\b(format-volume|clear-disk|initialize-disk)\\b", "\\bdiskpart\\b",
                "\\bmkfs(\\.\\w+)?\\b", "\\bdd\\b" CLAUSE "\\bof=/dev/" } },
        { "download_to_shell", RiskLevel::danger, "Runs code downloaded from the internet without showing it first.",
            { "\\b(curl|wget|iwr|irm|invoke-webrequest|invoke-restmethod)\\b[^|]*\\|\\s*(sudo\\s+)?(sh|bash|zsh|iex|invoke-expression|powershell|pwsh|cmd)\\b",
                "\\b(iex|invoke-expression)\\b.*\\b(downloadstring|iwr|irm|invoke-webrequest|invoke-restmethod)\\b" } },
        { "registry_delete", RiskLevel::danger, "Deletes Windows registry keys.",
            { "\\breg(\\.exe)?\\s+delete\\b", "\\b(remove-item|ri|del)\\b" CLAUSE "\\bhk(lm|cu|cr|u|cc)[:\\\\]" } },
        { "security_off", RiskLevel::danger, "Changes Defender, firewall or boot security settings.",
            { "\\bset-mppreference\\b" CLAUSE "-disable", "\\bbcdedit\\b",
                "\\bnetsh\\s+advfirewall\\b" CLAUSE "\\bstate\\s+off\\b" } },
        { "git_destructive", RiskLevel::caution, "Can throw away Git history or uncommitted work.",
            { "\\bgit\\s+push\\b" CLAUSE "(--force\\b|\\s-f\\b)", "\\bgit\\s+reset\\s+--hard\\b",
                "\\bgit\\s+clean\\s+-[a-z]*f" } },
        { "permissions_wide", RiskLevel::caution, "Changes ownership or permissions on a whole folder tree.",
            { "\\b(takeown|icacls)\\b" CLAUSE "\\s/[rt]\\b", "\\bchmod\\s+-r\\s+777\\b" } },
        { "power", RiskLevel::caution, "Shuts down or restarts the computer.",
            { "\\b(shutdown|stop-computer|restart-computer)\\b" } },
        { "encoded_command", RiskLevel::caution, "Runs a hidden (encoded) PowerShell command.",
            { "\\b(powershell|pwsh)(\\.exe)?\\b" CLAUSE "\\s-(e|enc|encodedcommand)\\s" } },
    };
    return value;
}

#undef CLAUSE

}

const char* to_string(RiskLevel level) noexcept
{
    return level == RiskLevel::danger ? "danger" : "caution";
}

std::vector<CommandWarning> check_command(const std::string& command)
{
    std::vector<CommandWarning> warnings;
    for (const auto& rule : rules()) {
        for (const auto* pattern : rule.patterns) {
            if (std::regex_search(command, std::regex(pattern, std::regex::ECMAScript | std::regex::icase))) {
                warnings.push_back(CommandWarning{ rule.id, rule.level, rule.message });
                break;
            }
        }
    }
    return warnings;
}

}
