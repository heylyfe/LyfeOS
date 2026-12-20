#pragma once

#include <chrono>
#include <string>
#include <vector>

namespace terminal {

struct LaunchTimingMark {
    std::string event;
    std::chrono::microseconds since_start;
    std::chrono::microseconds since_previous;
};

class LaunchBenchmarkSink {
public:
    virtual ~LaunchBenchmarkSink() = default;
    virtual void on_mark(const LaunchTimingMark& mark) = 0;
};

class LaunchTimer {
public:
    using Clock = std::chrono::steady_clock;
    using TimePoint = Clock::time_point;

    explicit LaunchTimer(LaunchBenchmarkSink* sink = nullptr);
    LaunchTimer(TimePoint started, LaunchBenchmarkSink* sink = nullptr);

    void mark(const std::string& event);
    void mark(const std::string& event, TimePoint at);
    const std::vector<LaunchTimingMark>& marks() const noexcept;

private:
    LaunchBenchmarkSink* sink_;
    TimePoint started_;
    TimePoint previous_;
    std::vector<LaunchTimingMark> marks_;
};

}
