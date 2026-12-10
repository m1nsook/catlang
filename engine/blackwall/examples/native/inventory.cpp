#include "blackwall.h"

#include <array>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <memory>
#include <stdexcept>
#include <string_view>
#include <thread>

static void check(bool condition, int line, const char *expression) {
    if (condition) {
        return;
    }
    uint8_t diagnostic[4096];
    size_t length = 0;
    (void)bw_diagnostic_copy(diagnostic, sizeof(diagnostic), &length);
    std::fprintf(stderr, "inventory.cpp:%d: %s\n%.*s\n", line, expression,
                 static_cast<int>(length), reinterpret_cast<const char *>(diagnostic));
    std::exit(EXIT_FAILURE);
}

#define CHECK(condition) check((condition), __LINE__, #condition)

static constexpr char source[] =
    "pub extern type Product\n"
    "extern fn create() -> Product\n"
    "extern fn copy(text: String?) -> String?\n"
    "pub fn issue() -> Product { return create() }\n"
    "pub fn describe(text: String?) -> String? { return copy(text) }\n";

struct Host {
    bw_type product{};
    bw_type optional{};
    bw_resource issued{};
    std::unique_ptr<int> item;
    unsigned calls{};
    bool fail{};
};

static bw_status report(bw_context context, std::string_view message) noexcept {
    (void)bw_context_error(context, reinterpret_cast<const uint8_t *>(message.data()), message.size());
    return BW_HOST;
}

extern "C" bw_status BW_CALL create(bw_context context, void *data, const bw_value *,
    size_t count, bw_value *result) noexcept {
    auto &host = *static_cast<Host *>(data);
    CHECK(count == 0);
    try {
        host.item = std::make_unique<int>(21);
        const auto status = bw_resource_issue(context, host.product, 21, &host.issued, result);
        if (status != BW_OK) {
            host.item.reset();
        }
        if (host.fail) {
            throw std::runtime_error("product creation rejected after issuance");
        }
        return status;
    } catch (const std::exception &error) {
        return report(context, error.what());
    } catch (...) {
        return report(context, "nonstandard C++ exception");
    }
}

extern "C" bw_status BW_CALL copy(bw_context context, void *data, const bw_value *args,
    size_t count, bw_value *result) noexcept {
    auto &host = *static_cast<Host *>(data);
    CHECK(count == 1);
    ++host.calls;
    bw_value payload = 0;
    CHECK(bw_value_payload(context, args[0], &payload) == BW_OK);
    if (payload == 0) {
        return bw_value_optional(context, host.optional, 0, result);
    }
    uint8_t bytes[64];
    size_t length;
    bw_value owned;
    CHECK(bw_value_copy_string(context, payload, bytes, sizeof(bytes), &length) == BW_OK);
    CHECK(bw_value_string(context, bytes, length, &owned) == BW_OK);
    return bw_value_optional(context, host.optional, owned, result);
}

static void registry_capacity() {
    std::array<bw_program, 128> programs{};
    for (auto &program : programs) {
        CHECK(bw_compile(BW_LIBRARY, nullptr, 0, &program) == BW_OK);
    }
    bw_program extra_program = 99;
    CHECK(bw_compile(BW_LIBRARY, nullptr, 0, &extra_program) == BW_TRAP && extra_program == 0);
    CHECK(bw_program_release(programs.back()) == BW_OK);
    CHECK(bw_compile(BW_LIBRARY, nullptr, 0, &programs.back()) == BW_OK);

    std::array<bw_runtime, 128> runtimes{};
    for (auto &runtime : runtimes) {
        CHECK(bw_runtime_create(programs.front(), nullptr, 0, nullptr, nullptr, &runtime) == BW_OK);
    }
    bw_runtime extra_runtime = 99;
    CHECK(bw_runtime_create(programs.front(), nullptr, 0, nullptr, nullptr, &extra_runtime) == BW_TRAP
          && extra_runtime == 0);
    CHECK(bw_runtime_close(runtimes.back()) == BW_OK);
    CHECK(bw_runtime_create(programs.front(), nullptr, 0, nullptr, nullptr, &runtimes.back()) == BW_OK);
    for (const auto runtime : runtimes) {
        CHECK(bw_runtime_close(runtime) == BW_OK);
    }
    for (const auto program : programs) {
        CHECK(bw_program_release(program) == BW_OK);
    }
}

int main(int argc, char **argv) {
    Host host;
    bw_program program = 0;
    CHECK(bw_compile(BW_LIBRARY, reinterpret_cast<const uint8_t *>(source), sizeof(source) - 1, &program) == BW_OK);
    bw_binding bindings[2]{};
    CHECK(bw_function_at(program, BW_EXTERN, 0, &bindings[0].declaration) == BW_OK);
    CHECK(bw_function_at(program, BW_EXTERN, 1, &bindings[1].declaration) == BW_OK);
    CHECK(bw_function_signature(program, bindings[0].declaration, &bindings[0].arity, &bindings[0].result) == BW_OK);
    CHECK(bw_function_signature(program, bindings[1].declaration, &bindings[1].arity, &bindings[1].result) == BW_OK);
    CHECK(bw_function_parameter(program, bindings[1].declaration, 0, &host.optional) == BW_OK);
    host.product = bindings[0].result;
    bindings[0].callback = create;
    bindings[1].callback = copy;
    bindings[0].user_data = &host;
    bindings[1].user_data = &host;
    bindings[1].parameters = &host.optional;

    bw_function issue, describe;
    CHECK(bw_function_at(program, BW_EXPORT, 0, &issue) == BW_OK);
    CHECK(bw_function_at(program, BW_EXPORT, 1, &describe) == BW_OK);
    bw_runtime runtime;
    CHECK(bw_runtime_create(program, bindings, 2, nullptr, nullptr, &runtime) == BW_OK);

    bw_program other_image;
    CHECK(bw_compile(BW_LIBRARY, reinterpret_cast<const uint8_t *>(source), sizeof(source) - 1, &other_image) == BW_OK);
    bw_runtime rejected = 99;
    CHECK(bw_runtime_create(other_image, bindings, 2, nullptr, nullptr, &rejected) == BW_INPUT && rejected == 0);
    CHECK(bw_program_release(other_image) == BW_OK);

    // Tokens passed to another thread are rejected. Thread exit also destroys
    // that thread's registry entries without calling any host function.
    bw_runtime abandoned;
    std::thread worker([&] {
        uint32_t state = 99;
        CHECK(bw_runtime_state(runtime, &state) == BW_INVALID_HANDLE && state == 0);
        CHECK(bw_program_release(program) == BW_INVALID_HANDLE);
        bw_program local;
        CHECK(bw_compile(BW_LIBRARY, nullptr, 0, &local) == BW_OK);
        CHECK(bw_runtime_create(local, nullptr, 0, nullptr, nullptr, &abandoned) == BW_OK);
    });
    worker.join();
    CHECK(bw_runtime_close(abandoned) == BW_INVALID_HANDLE);
    CHECK(bw_program_release(program) == BW_OK);

    bw_value value;
    CHECK(bw_invoke(runtime, issue, nullptr, 0, &value) == BW_OK);
    uint64_t cookie;
    CHECK(bw_resource_cookie(runtime, value, &cookie) == BW_OK && cookie == 21);
    CHECK(host.item && *host.item == 21);
    CHECK(bw_resource_revoke(runtime, host.issued) == BW_OK);
    host.item.reset();
    CHECK(bw_resource_cookie(runtime, value, &cookie) == BW_INPUT && cookie == 0);
    CHECK(bw_value_release(runtime, value) == BW_OK);

    host.fail = true;
    CHECK(bw_invoke(runtime, issue, nullptr, 0, &value) == BW_HOST && value == 0);
    CHECK(host.item && bw_resource_revoke(runtime, host.issued) == BW_OK);
    host.item.reset();

    constexpr uint8_t text[] = { 0x70, 0, 0xc3, 0xa9 };
    bw_value payload, optional, returned;
    CHECK(bw_value_optional(runtime, host.optional, 0, &optional) == BW_OK);
    CHECK(bw_invoke(runtime, describe, &optional, 1, &returned) == BW_OK);
    CHECK(bw_value_payload(runtime, returned, &payload) == BW_OK && payload == 0);
    CHECK(bw_value_release(runtime, returned) == BW_OK);
    CHECK(bw_value_release(runtime, optional) == BW_OK);
    CHECK(bw_value_string(runtime, text, sizeof(text), &payload) == BW_OK);
    CHECK(bw_value_optional(runtime, host.optional, payload, &optional) == BW_OK);
    CHECK(bw_value_release(runtime, payload) == BW_OK);
    for (unsigned i = 0; i < 320; ++i) {
        CHECK(bw_invoke(runtime, describe, &optional, 1, &returned) == BW_OK);
        CHECK(bw_value_payload(runtime, returned, &payload) == BW_OK && payload != 0);
        uint8_t copied[sizeof(text)];
        size_t size;
        CHECK(bw_value_copy_string(runtime, payload, copied, sizeof(copied), &size) == BW_OK);
        CHECK(size == sizeof(text) && std::memcmp(copied, text, size) == 0);
        CHECK(bw_value_release(runtime, payload) == BW_OK);
        CHECK(bw_value_release(runtime, returned) == BW_OK);
    }
    CHECK(bw_runtime_close(runtime) == BW_OK);

    if (argc == 2) {
        const std::string_view path{argv[1]};
        bw_program project;
        CHECK(bw_load_project(reinterpret_cast<const uint8_t *>(path.data()), path.size(), &project) == BW_OK);
        CHECK(bw_runtime_create(project, nullptr, 0, nullptr, nullptr, &runtime) == BW_OK);
        CHECK(bw_invoke_main(runtime) == BW_HOST); // M2 example uses print.
        CHECK(bw_program_release(project) == BW_OK);
        CHECK(bw_runtime_close(runtime) == BW_OK);
    }
    registry_capacity();
    std::printf("C++ inventory: resource 21, %u optional round trips\n", host.calls);
    return EXIT_SUCCESS;
}
