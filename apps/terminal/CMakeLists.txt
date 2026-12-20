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
endif()

if(WIN32)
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
    endif()
endif()
