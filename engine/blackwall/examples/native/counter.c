#include "blackwall.h"

#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

static void check(int condition, int line, const char *expression) {
    if (!condition) {
        uint8_t diagnostic[4096];
        size_t length = 0;
        (void)bw_diagnostic_copy(diagnostic, sizeof(diagnostic), &length);
        fprintf(stderr, "counter.c:%d: %s\n%.*s\n", line, expression,
                (int)length, (const char *)diagnostic);
        exit(EXIT_FAILURE);
    }
}

#define CHECK(condition) check((condition), __LINE__, #condition)

static const char source[] =
    "pub extern type Counter\n"
    "extern fn add(counter: Counter, amount: Int) -> Int\n"
    "pub struct Inventory { var amount: Int }\n"
    "pub fn create() -> Inventory { return new Inventory(amount: 0) }\n"
    "pub fn update(stock: Inventory, counter: Counter, amount: Int) -> Int {\n"
    "    stock.amount = add(counter, amount)\n"
    "    return stock.amount\n"
    "}\n"
    "pub fn read(stock: Inventory) -> Int { return stock.amount }\n"
    "pub fn trap(stock: Inventory) { stock.amount = 77; let bad = 1 / 0 }\n"
    "pub fn plain(amount: Int) -> Int { return amount + 1 }\n"
    "fn main() { print(\"embedded main\") }\n";

struct counter {
    uint64_t amount;
    bw_runtime runtime;
    bw_runtime other;
    bw_context expired;
    bw_value borrowed;
    bw_value owner;
    unsigned behavior;
    unsigned audit;
};

static bw_status BW_CALL add(bw_context context, void *user_data,
    const bw_value *args, size_t count, bw_value *result) {
    struct counter *counter = (struct counter *)user_data;
    uint64_t cookie;
    uint64_t amount;
    uint32_t kind;
    uint32_t state;
    static const uint8_t failure[] = "inventory callback rejected update";

    CHECK(count == 2);
    if (counter->audit) {
        CHECK(bw_runtime_state(counter->runtime, &state) == BW_OK && state == BW_RUNNING);
        CHECK(bw_runtime_close(counter->runtime) == BW_BUSY);
        CHECK(bw_invoke_main(counter->runtime) == BW_BUSY);
        CHECK(bw_invoke_main(counter->other) == BW_BUSY);
        CHECK(bw_value_release(counter->runtime, counter->owner) == BW_BUSY);
        CHECK(bw_value_type(context, counter->owner, &cookie) == BW_INPUT && cookie == 0);
        if (counter->expired != 0) {
            CHECK(bw_value_type(counter->expired, counter->borrowed, &cookie) == BW_INVALID_HANDLE);
            CHECK(bw_value_type(context, counter->borrowed, &cookie) == BW_INPUT);
        }
        counter->expired = context;
        counter->borrowed = args[0];
    }
    CHECK(bw_resource_cookie(context, args[0], &cookie) == BW_OK && cookie == 1);
    CHECK(bw_value_read_scalar(context, args[1], &kind, &amount) == BW_OK && kind == BW_INT64);
    if (counter->behavior == 1) {
        CHECK(bw_context_error(context, failure, sizeof(failure) - 1) == BW_OK);
        CHECK(bw_runtime_close(counter->runtime) == BW_BUSY);
        return BW_HOST;
    }
    if (counter->behavior == 2) {
        return BW_OK; /* The adapter initialized the absent result to zero. */
    }
    if (counter->behavior == 3) {
        *result = counter->owner;
        return BW_OK;
    }
    if (counter->behavior == 4) {
        uint8_t long_error[4097];
        memset(long_error, 'a', sizeof(long_error));
        CHECK(bw_context_error(context, long_error, sizeof(long_error)) == BW_INPUT);
        CHECK(bw_context_error(context, long_error, sizeof(long_error) - 1) == BW_OK);
        return BW_HOST;
    }
    counter->amount += amount;
    return bw_value_scalar(context, BW_INT64, counter->amount, result);
}

struct output_buffer {
    uint8_t data[48];
    size_t count;
    int fail;
};

static bw_status BW_CALL output(void *data, const uint8_t *bytes, size_t length) {
    struct output_buffer *buffer = (struct output_buffer *)data;
    if (buffer->fail || length > sizeof(buffer->data) - buffer->count) {
        return BW_HOST;
    }
    memcpy(buffer->data + buffer->count, bytes, length);
    buffer->count += length;
    return BW_OK;
}

static bw_function find_export(bw_program program, const char *name) {
    size_t count;
    size_t index;
    CHECK(bw_function_count(program, BW_EXPORT, &count) == BW_OK);
    for (index = 0; index < count; ++index) {
        bw_function function;
        uint8_t found[64];
        size_t length;
        CHECK(bw_function_at(program, BW_EXPORT, index, &function) == BW_OK);
        CHECK(bw_function_name(program, function, BW_NAME, found, sizeof(found), &length) == BW_OK);
        if (length == strlen(name) && memcmp(found, name, length) == 0) {
            return function;
        }
    }
    CHECK(0 && "export missing");
    return 0;
}

static uint64_t read_int(bw_runtime runtime, bw_value value) {
    uint64_t bits;
    uint32_t kind;
    CHECK(bw_value_read_scalar(runtime, value, &kind, &bits) == BW_OK && kind == BW_INT64);
    return bits;
}

static void diagnostic_contains(const char *message) {
    size_t required;
    uint8_t data[4097];
    CHECK(bw_diagnostic_copy(NULL, 0, &required) == BW_OK && required < sizeof(data));
    CHECK(bw_diagnostic_copy(data, 1, &required) == BW_SHORT_BUFFER);
    CHECK(bw_diagnostic_copy(data, sizeof(data) - 1, &required) == BW_OK);
    data[required] = 0;
    CHECK(strstr((const char *)data, message) != NULL);
}

static void scalar_and_buffer_checks(bw_runtime runtime) {
    struct scalar_case { uint32_t kind; uint64_t bits; };
    static const struct scalar_case scalars[] = {
        { BW_UNIT, 0 }, { BW_BOOL, 1 }, { BW_INT8, UINT64_MAX },
        { BW_INT16, 32767 }, { BW_INT32, 2147483647 },
        { BW_INT64, UINT64_C(0x8000000000000000) },
        { BW_UINT8, 255 }, { BW_UINT16, 65535 }, { BW_UINT32, UINT32_MAX },
        { BW_UINT64, UINT64_MAX }, { BW_FLOAT32, UINT64_C(0x3fa00000) },
        { BW_FLOAT64, UINT64_C(0x3ff4000000000000) }
    };
    static const uint8_t text[] = { 0x61, 0x00, 0xe2, 0x98, 0x83 };
    const uint8_t invalid[] = { 0xff };
    size_t i;
    size_t required;
    uint8_t bytes[sizeof(text)];
    bw_value value = 1;
    for (i = 0; i < sizeof(scalars) / sizeof(scalars[0]); ++i) {
        uint32_t kind;
        uint64_t bits;
        CHECK(bw_value_scalar(runtime, scalars[i].kind, scalars[i].bits, &value) == BW_OK);
        CHECK(bw_value_read_scalar(runtime, value, &kind, &bits) == BW_OK);
        CHECK(kind == scalars[i].kind && bits == scalars[i].bits);
        CHECK(bw_value_release(runtime, value) == BW_OK);
    }
    CHECK(bw_value_scalar(runtime, BW_BOOL, 2, &value) == BW_INPUT && value == 0);
    CHECK(bw_value_scalar(runtime, BW_INT8, 255, &value) == BW_INPUT && value == 0);
    CHECK(bw_value_scalar(runtime, BW_FLOAT32, UINT64_C(0x7f800000), &value) == BW_INPUT && value == 0);
    CHECK(bw_value_string(runtime, invalid, sizeof(invalid), &value) == BW_INPUT && value == 0);
    CHECK(bw_value_string(runtime, NULL, 1, &value) == BW_INPUT && value == 0);
    CHECK(bw_value_string(runtime, text, SIZE_MAX, &value) == BW_INPUT && value == 0);
    CHECK(bw_value_string(runtime, NULL, 0, &value) == BW_OK);
    CHECK(bw_value_release(runtime, value) == BW_OK);
    CHECK(bw_value_string(runtime, text, sizeof(text), &value) == BW_OK);
    CHECK(bw_value_copy_string(runtime, value, NULL, 0, &required) == BW_OK);
    CHECK(required == sizeof(text));
    memset(bytes, 0xaa, sizeof(bytes));
    CHECK(bw_value_copy_string(runtime, value, bytes, sizeof(bytes) - 1, &required) == BW_SHORT_BUFFER);
    CHECK(required == sizeof(text) && bytes[0] == 0xaa);
    CHECK(bw_value_copy_string(runtime, value, bytes, sizeof(bytes), &required) == BW_OK);
    CHECK(required == sizeof(text) && memcmp(bytes, text, sizeof(text)) == 0);
    CHECK(bw_value_release(runtime, value) == BW_OK);
    CHECK(bw_value_release(runtime, value) == BW_INPUT);
}

int main(int argc, char **argv) {
    bw_program program;
    bw_program temporary;
    bw_function native;
    bw_function create, update, read, trap, plain;
    bw_runtime runtime, other;
    bw_type params[2];
    bw_type result_type, child;
    bw_binding binding;
    bw_value values[3];
    bw_value original, result, aliased;
    bw_resource resource, duplicate;
    struct counter counter = { 40, 0, 0, 0, 0, 0, 0, 1 };
    struct output_buffer captured = { { 0 }, 0, 0 };
    size_t arity;
    uint32_t kind;
    uint64_t cookie;
    uint64_t misaligned[2];

    CHECK(bw_abi_version() == UINT32_C(0x00010000));
    CHECK(bw_compile(BW_APP, NULL, 0, &temporary) == BW_COMPILE && temporary == 0);
    CHECK(bw_compile(BW_LIBRARY, NULL, 0, &temporary) == BW_OK);
    CHECK(bw_program_release(temporary) == BW_OK);
    CHECK(bw_compile(BW_APP, (const uint8_t *)source, sizeof(source) - 1, NULL) == BW_INPUT);
    CHECK(bw_compile(BW_APP, (const uint8_t *)source, sizeof(source) - 1,
                     (bw_program *)((uintptr_t)misaligned + 1)) == BW_INPUT);
    CHECK(bw_compile(BW_APP, (const uint8_t *)source, sizeof(source) - 1, &program) == BW_OK);
    CHECK(bw_function_at(program, BW_EXTERN, 0, &native) == BW_OK);
    CHECK(bw_function_signature(program, native, &arity, &result_type) == BW_OK && arity == 2);
    CHECK(bw_function_parameter(program, native, 0, &params[0]) == BW_OK);
    CHECK(bw_function_parameter(program, native, 1, &params[1]) == BW_OK);
    CHECK(bw_type_describe(program, params[0], &kind, &child) == BW_OK && kind == BW_FOREIGN && child == 0);
    create = find_export(program, "create");
    update = find_export(program, "update");
    read = find_export(program, "read");
    trap = find_export(program, "trap");
    plain = find_export(program, "plain");

    CHECK(bw_runtime_create(program, NULL, 0, NULL, NULL, &runtime) == BW_INPUT && runtime == 0);
    binding.declaration = native;
    binding.parameters = params;
    binding.arity = arity;
    binding.result = params[0];
    binding.callback = add;
    binding.user_data = &counter;
    CHECK(bw_runtime_create(program, &binding, 1, NULL, NULL, &runtime) == BW_INPUT && runtime == 0);
    binding.result = result_type;
    binding.callback = NULL;
    CHECK(bw_runtime_create(program, &binding, 1, NULL, NULL, &runtime) == BW_INPUT && runtime == 0);
    binding.callback = add;
    CHECK(bw_runtime_create(program, &binding, 1, output, &captured, &runtime) == BW_OK);
    CHECK(bw_runtime_create(program, &binding, 1, NULL, NULL, &other) == BW_OK);
    counter.runtime = runtime;
    counter.other = other;
    CHECK(bw_program_release(program) == BW_OK);
    CHECK(bw_program_release(program) == BW_INVALID_HANDLE);
    CHECK(bw_invoke_main(runtime) == BW_OK);
    CHECK(captured.count == 14 && memcmp(captured.data, "embedded main\n", 14) == 0);
    CHECK(bw_invoke_main(other) == BW_HOST);
    captured.fail = 1;
    CHECK(bw_invoke_main(runtime) == BW_HOST);
    CHECK(bw_runtime_state(runtime, &kind) == BW_OK && kind == BW_READY);

    scalar_and_buffer_checks(runtime);
    CHECK(bw_invoke(runtime, create, NULL, 0, &original) == BW_OK);
    CHECK(bw_value_retain(runtime, original, &values[0]) == BW_OK && original != values[0]);
    CHECK(bw_value_release(runtime, original) == BW_OK);
    CHECK(bw_invoke(other, read, values, 1, &result) == BW_INPUT && result == 0);
    CHECK(bw_resource_issue(runtime, params[0], 1, &resource, &values[1]) == BW_OK);
    counter.owner = values[1];
    CHECK(bw_resource_issue(runtime, params[0], 1, &duplicate, &aliased) == BW_OK && resource != duplicate);
    CHECK(bw_value_scalar(runtime, BW_INT64, 2, &values[2]) == BW_OK);

    CHECK(bw_invoke(runtime, update, values, 3, &result) == BW_OK);
    CHECK(read_int(runtime, result) == 42);
    CHECK(bw_value_release(runtime, result) == BW_OK);
    CHECK(bw_value_type(counter.expired, counter.borrowed, &result_type) == BW_INVALID_HANDLE);
    CHECK(bw_value_release(runtime, counter.borrowed) == BW_INPUT);
    CHECK(bw_invoke(runtime, trap, values, 1, &result) == BW_TRAP && result == 0);
    diagnostic_contains("division by zero");
    CHECK(bw_invoke(runtime, read, values, 1, &result) == BW_OK);
    CHECK(read_int(runtime, result) == 77);
    CHECK(bw_value_release(runtime, result) == BW_OK);
    counter.behavior = 1;
    CHECK(bw_invoke(runtime, update, values, 3, &result) == BW_HOST && result == 0);
    diagnostic_contains("inventory callback rejected update");
    diagnostic_contains("at update");
    counter.behavior = 2;
    CHECK(bw_invoke(runtime, update, values, 3, &result) == BW_HOST && result == 0);
    counter.behavior = 3;
    CHECK(bw_invoke(runtime, update, values, 3, &result) == BW_HOST && result == 0);
    counter.behavior = 4;
    CHECK(bw_invoke(runtime, update, values, 3, &result) == BW_HOST && result == 0);
    CHECK(bw_diagnostic_copy(NULL, 0, &arity) == BW_OK && arity == 4096);
    counter.behavior = 0;

    if (argc == 2 && strcmp(argv[1], "--benchmark") == 0) {
        const unsigned iterations = 200000;
        unsigned i;
        clock_t start, after_plain, after_callback;
        counter.audit = 0;
        start = clock();
        for (i = 0; i < iterations; ++i) {
            CHECK(bw_invoke(runtime, plain, &values[2], 1, &result) == BW_OK);
            CHECK(bw_value_release(runtime, result) == BW_OK);
        }
        after_plain = clock();
        for (i = 0; i < iterations; ++i) {
            CHECK(bw_invoke(runtime, update, values, 3, &result) == BW_OK);
            CHECK(bw_value_release(runtime, result) == BW_OK);
        }
        after_callback = clock();
        printf("%u calls per case, plain %.3f ms, callback+mutation %.3f ms, checksum %" PRIu64 "\n",
               iterations, (double)(after_plain - start) * 1000.0 / CLOCKS_PER_SEC,
               (double)(after_callback - after_plain) * 1000.0 / CLOCKS_PER_SEC, counter.amount);
    }

    CHECK(bw_resource_revoke(runtime, resource) == BW_OK);
    CHECK(bw_resource_cookie(runtime, values[1], &cookie) == BW_INPUT && cookie == 0);
    CHECK(bw_resource_cookie(runtime, aliased, &cookie) == BW_OK && cookie == 1);
    CHECK(bw_invoke(runtime, update, values, 3, &result) == BW_HOST && result == 0);
    diagnostic_contains("revoked");
    CHECK(bw_resource_revoke(runtime, duplicate) == BW_OK);
    CHECK(bw_runtime_close(other) == BW_OK);
    CHECK(bw_runtime_close(runtime) == BW_OK);
    CHECK(bw_runtime_close(runtime) == BW_INVALID_HANDLE);
    puts("C inventory: 42, retained mutation: 77");
    return EXIT_SUCCESS;
}
