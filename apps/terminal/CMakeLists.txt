cmake_minimum_required(VERSION 3.20)
project(terminal LANGUAGES CXX)

function(terminal_compile_options target)
    if(MSVC)
        target_compile_options(${target} PRIVATE /W4 /WX /permissive- /EHsc /utf-8)
    else()
        target_compile_options(${target} PRIVATE -Wall -Wextra -Wpedantic -Werror)
    endif()
endfunction()

add_library(terminal_core
    src/agent.cpp
    src/agent_pane.cpp
    src/benchmark.cpp
    src/color_scheme.cpp
    src/command_history.cpp
    src/config.cpp
    src/history.cpp
    src/json.cpp
    src/launch.cpp
    src/model.cpp
    src/palette.cpp
    src/safety.cpp
    src/scrollback.cpp
    src/startup.cpp
    src/wt_import.cpp
)
target_include_directories(terminal_core
    PUBLIC
        ${CMAKE_CURRENT_SOURCE_DIR}/include
    PRIVATE
        ${CMAKE_CURRENT_SOURCE_DIR}/src
)
target_compile_features(terminal_core PUBLIC cxx_std_17)
terminal_compile_options(terminal_core)

add_executable(terminal_config src/config_main.cpp)
target_link_libraries(terminal_config PRIVATE terminal_core)
target_compile_features(terminal_config PRIVATE cxx_std_17)
terminal_compile_options(terminal_config)

include(CTest)
if(BUILD_TESTING)
    add_executable(terminal_tests tests/test_main.cpp)
    target_link_libraries(terminal_tests PRIVATE terminal_core)
    target_compile_features(terminal_tests PRIVATE cxx_std_17)
    terminal_compile_options(terminal_tests)
    add_test(NAME terminal_tests COMMAND terminal_tests)
    add_executable(terminal_extension_tests tests/test_extensions.cpp)
    target_link_libraries(terminal_extension_tests PRIVATE terminal_core)
    target_compile_features(terminal_extension_tests PRIVATE cxx_std_17)
    terminal_compile_options(terminal_extension_tests)
    add_test(NAME terminal_extension_tests COMMAND terminal_extension_tests)
    add_executable(terminal_agent_tests tests/test_agent.cpp)
    target_link_libraries(terminal_agent_tests PRIVATE terminal_core)
    target_compile_features(terminal_agent_tests PRIVATE cxx_std_17)
    terminal_compile_options(terminal_agent_tests)
    add_test(NAME terminal_agent_tests COMMAND terminal_agent_tests)
    add_executable(terminal_host_palette_tests tests/test_host_palette.cpp)
    target_link_libraries(terminal_host_palette_tests PRIVATE terminal_core)
    target_compile_features(terminal_host_palette_tests PRIVATE cxx_std_17)
    terminal_compile_options(terminal_host_palette_tests)
    add_test(NAME terminal_host_palette_tests COMMAND terminal_host_palette_tests)
    add_executable(terminal_picks_tests tests/test_picks.cpp)
    target_link_libraries(terminal_picks_tests PRIVATE terminal_core)
    target_compile_features(terminal_picks_tests PRIVATE cxx_std_17)
    terminal_compile_options(terminal_picks_tests)
    add_test(NAME terminal_picks_tests COMMAND terminal_picks_tests)
    add_executable(terminal_scrollback_tests tests/test_scrollback.cpp)
    target_link_libraries(terminal_scrollback_tests PRIVATE terminal_core)
    target_compile_features(terminal_scrollback_tests PRIVATE cxx_std_17)
    terminal_compile_options(terminal_scrollback_tests)
    add_test(NAME terminal_scrollback_tests COMMAND terminal_scrollback_tests)
    add_executable(terminal_color_scheme_tests tests/test_color_scheme.cpp)
    target_link_libraries(terminal_color_scheme_tests PRIVATE terminal_core)
    target_compile_features(terminal_color_scheme_tests PRIVATE cxx_std_17)
    terminal_compile_options(terminal_color_scheme_tests)
    add_test(NAME terminal_color_scheme_tests COMMAND terminal_color_scheme_tests)
    add_test(
        NAME terminal_config_valid
        COMMAND terminal_config validate --config ${CMAKE_CURRENT_SOURCE_DIR}/examples/owner-config.json
    )
    set_tests_properties(terminal_config_valid PROPERTIES
        PASS_REGULAR_EXPRESSION "OK: saved_profiles=3 projects=1 sessions=4"
    )
    add_test(
        NAME terminal_config_invalid
        COMMAND ${CMAKE_COMMAND}
            -DCONFIG_TOOL=$<TARGET_FILE:terminal_config>
            -DCONFIG_FILE=${CMAKE_CURRENT_SOURCE_DIR}/tests/invalid-config.json
            -P ${CMAKE_CURRENT_SOURCE_DIR}/tests/check_invalid_config.cmake
    )
    add_test(
        NAME terminal_cli_features
        COMMAND ${CMAKE_COMMAND}
            -DCONFIG_TOOL=$<TARGET_FILE:terminal_config>
            -DSOURCE_DIR=${CMAKE_CURRENT_SOURCE_DIR}
            -DWORK_DIR=${CMAKE_CURRENT_BINARY_DIR}/cli-feature-test
            -P ${CMAKE_CURRENT_SOURCE_DIR}/tests/check_cli_features.cmake
    )
endif()

if(WIN32)
    target_sources(terminal_core PRIVATE src/win32_agent_runner.cpp)
    add_executable(terminal_launcher src/win32_main.cpp)
    target_link_libraries(terminal_launcher PRIVATE terminal_core)
    target_compile_features(terminal_launcher PRIVATE cxx_std_17)
    target_compile_definitions(terminal_launcher PRIVATE WIN32_LEAN_AND_MEAN NOMINMAX UNICODE _UNICODE)
    terminal_compile_options(terminal_launcher)
    if(BUILD_TESTING)
        add_executable(terminal_owner_probe tests/owner_probe.cpp)
        target_compile_features(terminal_owner_probe PRIVATE cxx_std_17)
        target_compile_definitions(terminal_owner_probe PRIVATE WIN32_LEAN_AND_MEAN NOMINMAX UNICODE _UNICODE)
        terminal_compile_options(terminal_owner_probe)
        add_executable(terminal_agent_provider_probe tests/agent_provider_probe.cpp)
        target_compile_features(terminal_agent_provider_probe PRIVATE cxx_std_17)
        target_compile_definitions(terminal_agent_provider_probe PRIVATE WIN32_LEAN_AND_MEAN NOMINMAX UNICODE _UNICODE)
        terminal_compile_options(terminal_agent_provider_probe)
    endif()
endif()
