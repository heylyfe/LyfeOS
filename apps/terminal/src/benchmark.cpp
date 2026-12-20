#include "terminal/benchmark.h"

#include "terminal/model.h"

#include <utility>

namespace terminal {

LaunchTimer::LaunchTimer(LaunchBenchmarkSink* sink)
    : LaunchTimer(Clock::now(), sink)
{
}

LaunchTimer::LaunchTimer(TimePoint started, LaunchBenchmarkSink* sink)
    : sink_(sink), started_(started), previous_(started)
{
}

void LaunchTimer::mark(const std::string& event)
{
    mark(event, Clock::now());
}

void LaunchTimer::mark(const std::string& event, TimePoint at)
{
    if (event.empty()) {
        fail("invalid_timing_event", "timing event must not be empty");
    }
    for (const unsigned char character : event) {
        if (character == 0 || character < 0x20 || character == 0x7f) {
            fail("invalid_timing_event", "timing event contains a control character");
        }
    }
    if (at < previous_) {
        fail("non_monotonic_clock", "timing marks must be monotonic");
    }
    LaunchTimingMark mark{
        event,
        std::chrono::duration_cast<std::chrono::microseconds>(at - started_),
        std::chrono::duration_cast<std::chrono::microseconds>(at - previous_),
    };
    previous_ = at;
    marks_.push_back(mark);
    if (sink_ != nullptr) {
        sink_->on_mark(marks_.back());
    }
}

const std::vector<LaunchTimingMark>& LaunchTimer::marks() const noexcept
{
    return marks_;
}

}
