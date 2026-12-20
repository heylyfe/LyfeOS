#include "terminal/startup.h"

#include "terminal/model.h"

#include <utility>

namespace terminal {
namespace {

struct Season {
    const char* kanji;
    const char* romaji;
    const char* image;
};

Season season_for(int month)
{
    if (month == 12 || month <= 2) {
        return { "冬", "fuyu", "frost on the pine" };
    }
    if (month <= 5) {
        return { "春", "haru", "plum blossoms open" };
    }
    if (month <= 8) {
        return { "夏", "natsu", "cicadas in the cedar" };
    }
    return { "秋", "aki", "maple leaves drift" };
}

std::pair<const char*, const char*> time_for(int hour)
{
    if (hour >= 5 && hour <= 10) {
        return { "朝", "asa" };
    }
    if (hour >= 11 && hour <= 16) {
        return { "昼", "hiru" };
    }
    if (hour >= 17 && hour <= 20) {
        return { "夕", "yuu" };
    }
    return { "夜", "yoru" };
}

}

std::string startup_line(const StartupContext& context)
{
    if (context.month < 1 || context.month > 12 || context.hour < 0 || context.hour > 23
        || context.day_of_year < 1 || context.day_of_year > 366) {
        fail("invalid_startup_context", "month, hour or day of year out of range");
    }
    const auto season = season_for(context.month);
    const auto time = time_for(context.hour);
    std::string line = context.ascii_only
        ? std::string("<> ") + season.romaji + " no " + time.second + " . " + context.project_name + " > "
            + context.session_name + " . " + season.image
        : std::string("\xE2\x97\x87 ") + season.kanji + "\xE3\x81\xAE" + time.first + " \xC2\xB7 "
            + context.project_name + " \xE2\x96\xB8 " + context.session_name + " \xC2\xB7 " + season.image;
    if (context.day_of_year % 29 == 0) {
        line += "  =^..^=";
    }
    return line;
}

}
