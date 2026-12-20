#include "json.h"

#include "terminal/model.h"

#include <charconv>
#include <iomanip>
#include <sstream>
#include <utility>

namespace terminal::detail {
namespace {

void append_utf8(std::string& output, std::uint32_t codepoint)
{
    if (codepoint <= 0x7f) {
        output.push_back(static_cast<char>(codepoint));
    } else if (codepoint <= 0x7ff) {
        output.push_back(static_cast<char>(0xc0 | (codepoint >> 6)));
        output.push_back(static_cast<char>(0x80 | (codepoint & 0x3f)));
    } else if (codepoint <= 0xffff) {
        output.push_back(static_cast<char>(0xe0 | (codepoint >> 12)));
        output.push_back(static_cast<char>(0x80 | ((codepoint >> 6) & 0x3f)));
        output.push_back(static_cast<char>(0x80 | (codepoint & 0x3f)));
    } else {
        output.push_back(static_cast<char>(0xf0 | (codepoint >> 18)));
        output.push_back(static_cast<char>(0x80 | ((codepoint >> 12) & 0x3f)));
        output.push_back(static_cast<char>(0x80 | ((codepoint >> 6) & 0x3f)));
        output.push_back(static_cast<char>(0x80 | (codepoint & 0x3f)));
    }
}

class Parser {
public:
    explicit Parser(const std::string& text) : text_(text) {}

    Json parse()
    {
        if (text_.size() >= 3
            && static_cast<unsigned char>(text_[0]) == 0xef
            && static_cast<unsigned char>(text_[1]) == 0xbb
            && static_cast<unsigned char>(text_[2]) == 0xbf) {
            position_ = 3;
        }
        skip_whitespace();
        auto result = parse_value(0);
        skip_whitespace();
        if (position_ != text_.size()) {
            fail("invalid_json", "unexpected trailing JSON content");
        }
        return result;
    }

private:
    const std::string& text_;
    std::size_t position_ = 0;

    void skip_whitespace() noexcept
    {
        while (position_ < text_.size()) {
            const char character = text_[position_];
            if (character != ' ' && character != '\t' && character != '\r' && character != '\n') {
                break;
            }
            ++position_;
        }
    }

    char take()
    {
        if (position_ >= text_.size()) {
            fail("invalid_json", "unexpected end of JSON input");
        }
        return text_[position_++];
    }

    void expect(char expected)
    {
        if (take() != expected) {
            fail("invalid_json", "unexpected JSON token");
        }
    }

    Json parse_value(unsigned depth)
    {
        if (depth > 128) {
            fail("invalid_json", "JSON nesting is too deep");
        }
        if (position_ >= text_.size()) {
            fail("invalid_json", "expected a JSON value");
        }
        switch (text_[position_]) {
        case 'n':
            consume_literal("null");
            return Json();
        case 't':
            consume_literal("true");
            return Json(true);
        case 'f':
            consume_literal("false");
            return Json(false);
        case '"':
            return Json(parse_string());
        case '[':
            return parse_array(depth + 1);
        case '{':
            return parse_object(depth + 1);
        default:
            if (text_[position_] == '-' || (text_[position_] >= '0' && text_[position_] <= '9')) {
                return Json(parse_number());
            }
            fail("invalid_json", "expected a JSON value");
        }
    }

    void consume_literal(const char* literal)
    {
        while (*literal != '\0') {
            if (take() != *literal) {
                fail("invalid_json", "invalid JSON literal");
            }
            ++literal;
        }
    }

    std::uint32_t parse_hex_quad()
    {
        std::uint32_t value = 0;
        for (int index = 0; index < 4; ++index) {
            const char character = take();
            value <<= 4;
            if (character >= '0' && character <= '9') {
                value |= static_cast<std::uint32_t>(character - '0');
            } else if (character >= 'a' && character <= 'f') {
                value |= static_cast<std::uint32_t>(character - 'a' + 10);
            } else if (character >= 'A' && character <= 'F') {
                value |= static_cast<std::uint32_t>(character - 'A' + 10);
            } else {
                fail("invalid_json", "invalid Unicode escape");
            }
        }
        return value;
    }

    std::string parse_string()
    {
        expect('"');
        std::string output;
        while (true) {
            const unsigned char character = static_cast<unsigned char>(take());
            if (character == '"') {
                break;
            }
            if (character < 0x20) {
                fail("invalid_json", "unescaped control character in JSON string");
            }
            if (character != '\\') {
                output.push_back(static_cast<char>(character));
                continue;
            }
            switch (take()) {
            case '"':
                output.push_back('"');
                break;
            case '\\':
                output.push_back('\\');
                break;
            case '/':
                output.push_back('/');
                break;
            case 'b':
                output.push_back('\b');
                break;
            case 'f':
                output.push_back('\f');
                break;
            case 'n':
                output.push_back('\n');
                break;
            case 'r':
                output.push_back('\r');
                break;
            case 't':
                output.push_back('\t');
                break;
            case 'u': {
                auto codepoint = parse_hex_quad();
                if (codepoint >= 0xd800 && codepoint <= 0xdbff) {
                    if (take() != '\\' || take() != 'u') {
                        fail("invalid_json", "missing low surrogate");
                    }
                    const auto low = parse_hex_quad();
                    if (low < 0xdc00 || low > 0xdfff) {
                        fail("invalid_json", "invalid low surrogate");
                    }
                    codepoint = 0x10000 + ((codepoint - 0xd800) << 10) + (low - 0xdc00);
                } else if (codepoint >= 0xdc00 && codepoint <= 0xdfff) {
                    fail("invalid_json", "unexpected low surrogate");
                }
                append_utf8(output, codepoint);
                break;
            }
            default:
                fail("invalid_json", "invalid JSON string escape");
            }
        }
        if (!is_valid_utf8(output)) {
            fail("invalid_json", "JSON string is not valid UTF-8");
        }
        return output;
    }

    Json parse_array(unsigned depth)
    {
        expect('[');
        skip_whitespace();
        Json::Array values;
        if (position_ < text_.size() && text_[position_] == ']') {
            ++position_;
            return Json(std::move(values));
        }
        while (true) {
            skip_whitespace();
            values.push_back(parse_value(depth));
            skip_whitespace();
            const char delimiter = take();
            if (delimiter == ']') {
                break;
            }
            if (delimiter != ',') {
                fail("invalid_json", "expected ',' or ']' in array");
            }
        }
        return Json(std::move(values));
    }

    Json parse_object(unsigned depth)
    {
        expect('{');
        skip_whitespace();
        Json::Object values;
        if (position_ < text_.size() && text_[position_] == '}') {
            ++position_;
            return Json(std::move(values));
        }
        while (true) {
            skip_whitespace();
            if (position_ >= text_.size() || text_[position_] != '"') {
                fail("invalid_json", "expected an object key");
            }
            auto key = parse_string();
            skip_whitespace();
            expect(':');
            skip_whitespace();
            if (!values.emplace(key, parse_value(depth)).second) {
                fail("invalid_json", "duplicate object key: " + key);
            }
            skip_whitespace();
            const char delimiter = take();
            if (delimiter == '}') {
                break;
            }
            if (delimiter != ',') {
                fail("invalid_json", "expected ',' or '}' in object");
            }
        }
        return Json(std::move(values));
    }

    std::int64_t parse_number()
    {
        const auto start = position_;
        if (text_[position_] == '-') {
            ++position_;
        }
        if (position_ >= text_.size()) {
            fail("invalid_json", "invalid JSON number");
        }
        if (text_[position_] == '0') {
            ++position_;
            if (position_ < text_.size() && text_[position_] >= '0' && text_[position_] <= '9') {
                fail("invalid_json", "leading zero in JSON number");
            }
        } else {
            if (text_[position_] < '1' || text_[position_] > '9') {
                fail("invalid_json", "invalid JSON number");
            }
            while (position_ < text_.size() && text_[position_] >= '0' && text_[position_] <= '9') {
                ++position_;
            }
        }
        if (position_ < text_.size()
            && (text_[position_] == '.' || text_[position_] == 'e' || text_[position_] == 'E')) {
            fail("invalid_json", "only integer JSON numbers are supported");
        }
        std::int64_t value = 0;
        const auto result = std::from_chars(text_.data() + start, text_.data() + position_, value);
        if (result.ec != std::errc() || result.ptr != text_.data() + position_) {
            fail("invalid_json", "JSON integer is out of range");
        }
        return value;
    }
};

void stringify_into(const Json& value, std::string& output);

void stringify_string(const std::string& value, std::string& output)
{
    if (!is_valid_utf8(value)) {
        fail("invalid_utf8", "cannot serialize invalid UTF-8");
    }
    static constexpr char hex[] = "0123456789abcdef";
    output.push_back('"');
    for (const unsigned char character : value) {
        switch (character) {
        case '"':
            output += "\\\"";
            break;
        case '\\':
            output += "\\\\";
            break;
        case '\b':
            output += "\\b";
            break;
        case '\f':
            output += "\\f";
            break;
        case '\n':
            output += "\\n";
            break;
        case '\r':
            output += "\\r";
            break;
        case '\t':
            output += "\\t";
            break;
        default:
            if (character < 0x20) {
                output += "\\u00";
                output.push_back(hex[(character >> 4) & 0x0f]);
                output.push_back(hex[character & 0x0f]);
            } else {
                output.push_back(static_cast<char>(character));
            }
        }
    }
    output.push_back('"');
}

void stringify_into(const Json& value, std::string& output)
{
    if (value.is_null()) {
        output += "null";
    } else if (value.is_bool()) {
        output += value.as_bool() ? "true" : "false";
    } else if (value.is_number()) {
        output += std::to_string(value.as_number());
    } else if (value.is_string()) {
        stringify_string(value.as_string(), output);
    } else if (value.is_array()) {
        output.push_back('[');
        bool first = true;
        for (const auto& element : value.as_array()) {
            if (!first) {
                output.push_back(',');
            }
            first = false;
            stringify_into(element, output);
        }
        output.push_back(']');
    } else {
        output.push_back('{');
        bool first = true;
        for (const auto& entry : value.as_object()) {
            if (!first) {
                output.push_back(',');
            }
            first = false;
            stringify_string(entry.first, output);
            output.push_back(':');
            stringify_into(entry.second, output);
        }
        output.push_back('}');
    }
}

}

Json Json::object()
{
    return Json(Object{});
}

Json Json::array()
{
    return Json(Array{});
}

bool Json::is_null() const noexcept
{
    return std::holds_alternative<std::nullptr_t>(value_);
}

bool Json::is_bool() const noexcept
{
    return std::holds_alternative<bool>(value_);
}

bool Json::is_number() const noexcept
{
    return std::holds_alternative<std::int64_t>(value_);
}

bool Json::is_string() const noexcept
{
    return std::holds_alternative<std::string>(value_);
}

bool Json::is_array() const noexcept
{
    return std::holds_alternative<Array>(value_);
}

bool Json::is_object() const noexcept
{
    return std::holds_alternative<Object>(value_);
}

bool Json::as_bool() const
{
    if (!is_bool()) {
        fail("invalid_json_type", "expected a Boolean");
    }
    return std::get<bool>(value_);
}

std::int64_t Json::as_number() const
{
    if (!is_number()) {
        fail("invalid_json_type", "expected an integer");
    }
    return std::get<std::int64_t>(value_);
}

const std::string& Json::as_string() const
{
    if (!is_string()) {
        fail("invalid_json_type", "expected a string");
    }
    return std::get<std::string>(value_);
}

const Json::Array& Json::as_array() const
{
    if (!is_array()) {
        fail("invalid_json_type", "expected an array");
    }
    return std::get<Array>(value_);
}

const Json::Object& Json::as_object() const
{
    if (!is_object()) {
        fail("invalid_json_type", "expected an object");
    }
    return std::get<Object>(value_);
}

Json::Array& Json::as_array()
{
    if (!is_array()) {
        fail("invalid_json_type", "expected an array");
    }
    return std::get<Array>(value_);
}

Json::Object& Json::as_object()
{
    if (!is_object()) {
        fail("invalid_json_type", "expected an object");
    }
    return std::get<Object>(value_);
}

const Json::Value& Json::value() const noexcept
{
    return value_;
}

Json parse_json(const std::string& text)
{
    return Parser(text).parse();
}

std::string stringify_json(const Json& value)
{
    std::string output;
    stringify_into(value, output);
    return output;
}

bool is_valid_utf8(const std::string& text) noexcept
{
    std::size_t index = 0;
    while (index < text.size()) {
        const auto first = static_cast<unsigned char>(text[index++]);
        if (first <= 0x7f) {
            continue;
        }
        int continuation_count = 0;
        std::uint32_t codepoint = 0;
        std::uint32_t minimum = 0;
        if (first >= 0xc2 && first <= 0xdf) {
            continuation_count = 1;
            codepoint = first & 0x1f;
            minimum = 0x80;
        } else if (first >= 0xe0 && first <= 0xef) {
            continuation_count = 2;
            codepoint = first & 0x0f;
            minimum = 0x800;
        } else if (first >= 0xf0 && first <= 0xf4) {
            continuation_count = 3;
            codepoint = first & 0x07;
            minimum = 0x10000;
        } else {
            return false;
        }
        if (index + continuation_count > text.size()) {
            return false;
        }
        for (int count = 0; count < continuation_count; ++count) {
            const auto next = static_cast<unsigned char>(text[index++]);
            if ((next & 0xc0) != 0x80) {
                return false;
            }
            codepoint = (codepoint << 6) | (next & 0x3f);
        }
        if (codepoint < minimum || codepoint > 0x10ffff || (codepoint >= 0xd800 && codepoint <= 0xdfff)) {
            return false;
        }
    }
    return true;
}

}
