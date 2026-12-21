file(REMOVE_RECURSE "${WORK_DIR}")
file(MAKE_DIRECTORY "${WORK_DIR}")
set(source "${SOURCE_DIR}/tests/wt-settings.jsonc")
set(destination "${WORK_DIR}/imported.json")
file(SHA256 "${source}" source_before)
execute_process(
    COMMAND "${CONFIG_TOOL}" import-wt --source "${source}" --config "${destination}" --project-root "D:\\Work Space"
    RESULT_VARIABLE result
    OUTPUT_VARIABLE output
    ERROR_VARIABLE error
)
if(NOT result EQUAL 0)
    message(FATAL_ERROR "import failed: ${output}${error}")
endif()
if(NOT output MATCHES "OK: imported_profiles=1 imported_sessions=1 skipped_profiles=1 warnings=1")
    message(FATAL_ERROR "unexpected import output: ${output}${error}")
endif()
file(SHA256 "${source}" source_after)
if(NOT source_before STREQUAL source_after)
    message(FATAL_ERROR "import modified its source")
endif()
execute_process(
    COMMAND "${CONFIG_TOOL}" validate --config "${destination}"
    RESULT_VARIABLE result
    OUTPUT_VARIABLE output
    ERROR_VARIABLE error
)
if(NOT result EQUAL 0 OR NOT output MATCHES "OK: saved_profiles=3 projects=1 sessions=1")
    message(FATAL_ERROR "imported config did not validate: ${output}${error}")
endif()
execute_process(
    COMMAND "${CONFIG_TOOL}" import-wt --source "${source}" --config "${source}" --project-root "D:\\Work Space"
    RESULT_VARIABLE result
    OUTPUT_VARIABLE output
    ERROR_VARIABLE error
)
if(result EQUAL 0)
    message(FATAL_ERROR "same-file import was accepted")
endif()
file(SHA256 "${source}" source_after_same_file)
if(NOT source_before STREQUAL source_after_same_file)
    message(FATAL_ERROR "same-file import modified its source")
endif()
set(recent "${WORK_DIR}/recent.json")
configure_file("${SOURCE_DIR}/tests/recent-config.json" "${recent}" COPYONLY)
execute_process(
    COMMAND "${CONFIG_TOOL}" recent --config "${recent}"
    RESULT_VARIABLE result
    OUTPUT_VARIABLE output
    ERROR_VARIABLE error
)
if(NOT result EQUAL 0 OR NOT output MATCHES "p2/s2\np1/s1\nOK: recent_sessions=2")
    message(FATAL_ERROR "unexpected recent output: ${output}${error}")
endif()
execute_process(
    COMMAND "${CONFIG_TOOL}" clear-recent --config "${recent}"
    RESULT_VARIABLE result
    OUTPUT_VARIABLE output
    ERROR_VARIABLE error
)
if(NOT result EQUAL 0 OR NOT output MATCHES "OK: recent_sessions=0")
    message(FATAL_ERROR "clear-recent failed: ${output}${error}")
endif()
execute_process(
    COMMAND "${CONFIG_TOOL}" recent --config "${recent}"
    RESULT_VARIABLE result
    OUTPUT_VARIABLE output
    ERROR_VARIABLE error
)
if(NOT result EQUAL 0 OR NOT output MATCHES "OK: recent_sessions=0")
    message(FATAL_ERROR "recent list was not cleared: ${output}${error}")
endif()
execute_process(
    COMMAND "${CONFIG_TOOL}" palette --config "${SOURCE_DIR}/examples/owner-config.json" --query "zzzz-no-match"
    RESULT_VARIABLE result
    OUTPUT_VARIABLE output
    ERROR_VARIABLE error
)
if(NOT result EQUAL 0 OR NOT output MATCHES "OK: matches=0")
    message(FATAL_ERROR "palette no-match failed: ${output}${error}")
endif()
execute_process(
    COMMAND "${CONFIG_TOOL}" palette --config "${SOURCE_DIR}/examples/owner-config.json" --query "own cmd"
    RESULT_VARIABLE result
    OUTPUT_VARIABLE output
    ERROR_VARIABLE error
)
if(NOT result EQUAL 0 OR NOT output MATCHES "^launch\towner/cmd\tOwner acceptance / Owner Cmd\n")
    message(FATAL_ERROR "palette ranking failed: ${output}${error}")
endif()
set(fragment "${WORK_DIR}/lyfeos-schemes.json")
execute_process(
    COMMAND "${CONFIG_TOOL}" scheme --format wt --output "${fragment}"
    RESULT_VARIABLE result
    OUTPUT_VARIABLE output
    ERROR_VARIABLE error
)
file(READ "${fragment}" fragment_text)
if(NOT result EQUAL 0 OR NOT fragment_text MATCHES "\"name\": \"LyfeOS Dark\"" OR NOT fragment_text MATCHES "\"name\": \"LyfeOS Light\"")
    message(FATAL_ERROR "scheme fragment failed: ${output}${error}")
endif()
execute_process(
    COMMAND "${CONFIG_TOOL}" scheme --format wt --output "${fragment}"
    RESULT_VARIABLE result
    OUTPUT_VARIABLE output
    ERROR_VARIABLE error
)
if(result EQUAL 0 OR NOT error MATCHES "refusing to overwrite")
    message(FATAL_ERROR "scheme overwrote an existing file: ${output}${error}")
endif()
execute_process(
    COMMAND "${CONFIG_TOOL}" scheme --format alacritty --theme light
    RESULT_VARIABLE result
    OUTPUT_VARIABLE output
    ERROR_VARIABLE error
)
if(NOT result EQUAL 0 OR NOT output MATCHES "\\[colors.bright\\]")
    message(FATAL_ERROR "alacritty scheme failed: ${output}${error}")
endif()
execute_process(
    COMMAND "${CONFIG_TOOL}" scheme --format vscode
    RESULT_VARIABLE result
    OUTPUT_VARIABLE output
    ERROR_VARIABLE error
)
if(NOT result EQUAL 2)
    message(FATAL_ERROR "unknown scheme format was accepted: ${output}${error}")
endif()
set(scrollback "${SOURCE_DIR}/tests/scrollback-history.jsonl")
execute_process(
    COMMAND "${CONFIG_TOOL}" copy-last-output --history "${scrollback}"
    RESULT_VARIABLE result
    OUTPUT_VARIABLE output
    ERROR_VARIABLE error
)
if(NOT result EQUAL 0 OR NOT output STREQUAL "error unresolved import\nUse git status\n")
    message(FATAL_ERROR "copy-last-output failed: ${output}${error}")
endif()
execute_process(
    COMMAND "${CONFIG_TOOL}" search-scrollback --history "${scrollback}" --query "GIT"
    RESULT_VARIABLE result
    OUTPUT_VARIABLE output
    ERROR_VARIABLE error
)
if(NOT result EQUAL 0 OR NOT output STREQUAL "1:2\tUse git status\n0:0\tgit status\nOK: matches=2\n")
    message(FATAL_ERROR "search-scrollback failed: ${output}${error}")
endif()
execute_process(
    COMMAND "${CONFIG_TOOL}" palette --config "${SOURCE_DIR}/examples/owner-config.json" --query "copy output"
    RESULT_VARIABLE result
    OUTPUT_VARIABLE output
    ERROR_VARIABLE error
)
if(NOT result EQUAL 0 OR NOT output STREQUAL "copy-last-output\t\tCopy last output\nOK: matches=1\n")
    message(FATAL_ERROR "palette copy action failed: ${output}${error}")
endif()
message(STATUS "CLI feature checks passed")
