execute_process(
    COMMAND "${CONFIG_TOOL}" validate --config "${CONFIG_FILE}"
    RESULT_VARIABLE result
    OUTPUT_VARIABLE output
    ERROR_VARIABLE error
)
set(log "${output}${error}")
if(result EQUAL 0)
    message(FATAL_ERROR "invalid configuration was accepted: ${log}")
endif()
if(NOT log MATCHES "profile not found: missing")
    message(FATAL_ERROR "unexpected diagnostic: ${log}")
endif()
message(STATUS "rejected invalid configuration: ${log}")
