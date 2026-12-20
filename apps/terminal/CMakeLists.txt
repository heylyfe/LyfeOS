cmake_minimum_required(VERSION 3.20)
project(terminal LANGUAGES CXX)

add_library(terminal_core
    src/config.cpp
    src/json.cpp
    src/launch.cpp
    src/model.cpp
)
target_include_directories(terminal_core
    PUBLIC
        ${CMAKE_CURRENT_SOURCE_DIR}/include
    PRIVATE
        ${CMAKE_CURRENT_SOURCE_DIR}/src
)
target_compile_features(terminal_core PUBLIC cxx_std_17)

if(MSVC)
    target_compile_options(terminal_core PRIVATE /W4 /WX /permissive- /EHsc /utf-8)
else()
    target_compile_options(terminal_core PRIVATE -Wall -Wextra -Wpedantic -Werror)
endif()

include(CTest)
if(BUILD_TESTING)
    add_executable(terminal_tests tests/test_main.cpp)
    target_link_libraries(terminal_tests PRIVATE terminal_core)
    target_compile_features(terminal_tests PRIVATE cxx_std_17)
    if(MSVC)
        target_compile_options(terminal_tests PRIVATE /W4 /WX /permissive- /EHsc /utf-8)
    else()
        target_compile_options(terminal_tests PRIVATE -Wall -Wextra -Wpedantic -Werror)
    endif()
    add_test(NAME terminal_tests COMMAND terminal_tests)
endif()

if(WIN32)
    add_executable(terminal_launcher src/win32_main.cpp)
    target_link_libraries(terminal_launcher PRIVATE terminal_core)
    target_compile_features(terminal_launcher PRIVATE cxx_std_17)
    target_compile_definitions(terminal_launcher PRIVATE WIN32_LEAN_AND_MEAN NOMINMAX UNICODE _UNICODE)
    if(MSVC)
        target_compile_options(terminal_launcher PRIVATE /W4 /WX /permissive- /EHsc /utf-8)
    endif()
endif()
