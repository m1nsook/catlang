#ifndef BLACKWALL_H_INCLUDED
#define BLACKWALL_H_INCLUDED

#include <stddef.h>
#include <stdint.h>

#if defined(_WIN32)
#  define BW_CALL __cdecl
#  define BW_API __declspec(dllimport)
#else
#  define BW_CALL
#  define BW_API
#endif

#ifdef __cplusplus
extern "C" {
#endif

/* Experimental ABI 1.0. Every token is opaque, owner-thread-affine, and
 * invalid at zero. Integers in these typedefs do not imply C enum layout. */
typedef uint32_t bw_status;
typedef uint64_t bw_program;
typedef uint64_t bw_runtime;
typedef uint64_t bw_function;
typedef uint64_t bw_type;
typedef uint64_t bw_value;
typedef uint64_t bw_resource;
typedef uint64_t bw_context;

#define BW_OK              0u
#define BW_INPUT           1u
#define BW_COMPILE         2u
#define BW_TRAP            3u
#define BW_HOST            4u
#define BW_INTERNAL        5u
#define BW_INVALID_HANDLE  6u
#define BW_BUSY            7u
#define BW_SHORT_BUFFER    8u

#define BW_APP     1u
#define BW_LIBRARY 2u
#define BW_EXTERN  1u
#define BW_EXPORT  2u
#define BW_READY   1u
#define BW_RUNNING 2u
#define BW_FAULTED 3u

#define BW_UNIT     1u
#define BW_BOOL     2u
#define BW_INT8     3u
#define BW_INT16    4u
#define BW_INT32    5u
#define BW_INT64    6u
#define BW_UINT8    7u
#define BW_UINT16   8u
#define BW_UINT32   9u
#define BW_UINT64   10u
#define BW_FLOAT32  11u
#define BW_FLOAT64  12u
#define BW_STRING   13u
#define BW_OPTIONAL 14u
#define BW_ARRAY    15u
#define BW_RECORD   16u
#define BW_ENUM     17u
#define BW_FOREIGN  18u

#define BW_PACKAGE 1u
#define BW_MODULE  2u
#define BW_NAME    3u

/*
 * Input memory is initialized, accessible and borrowed only during the call.
 * Required outputs point to writable, aligned storage and do not overlap each
 * other or inputs. NULL is allowed for empty arrays/buffers. Valid scalar
 * outputs are zeroed before work and stay zero on failure, except for the
 * required length on BW_SHORT_BUFFER. Copy operations transfer complete
 * length-delimited bytes and never append NUL or write a partial string.
 * A NULL/0 output buffer is a successful required-length query.
 *
 * Callbacks run synchronously. User data is borrowed until runtime close.
 * Argument and temporary value tokens expire when a callback returns and
 * are accessible only through its context. A success must publish a typed
 * result (even for Unit). Callback byte/token arrays are borrowed for that
 * call. Callbacks must return normally, including on C++ exceptions.
 * Never unwind or longjmp across the ABI. Runtime operations from callbacks
 * return BW_BUSY except that querying runtime state is allowed. The host
 * keeps resources live until revoke or close and owns their destruction.
 */
typedef bw_status (BW_CALL *bw_native_callback)(
    bw_context context, void *user_data, const bw_value *arguments,
    size_t count, bw_value *result);
typedef bw_status (BW_CALL *bw_output_callback)(
    void *user_data, const uint8_t *bytes, size_t length);

typedef struct bw_binding {
    bw_function declaration;
    const bw_type *parameters;
    size_t arity;
    bw_type result;
    bw_native_callback callback;
    void *user_data;
} bw_binding;

/* Major in the high 16 bits, minor in the low 16 bits. */
BW_API uint32_t BW_CALL bw_abi_version(void);
BW_API bw_status BW_CALL bw_compile(uint32_t mode, const uint8_t *source,
    size_t length, bw_program *program);
BW_API bw_status BW_CALL bw_load_project(const uint8_t *path, size_t length,
    bw_program *program);
BW_API bw_status BW_CALL bw_program_release(bw_program program);
BW_API bw_status BW_CALL bw_type_count(bw_program program, size_t *count);
BW_API bw_status BW_CALL bw_type_at(bw_program program, size_t index, bw_type *type);
BW_API bw_status BW_CALL bw_type_describe(bw_program program, bw_type type,
    uint32_t *kind, bw_type *inner);
BW_API bw_status BW_CALL bw_type_name(bw_program program, bw_type type,
    uint32_t component, uint8_t *buffer, size_t capacity, size_t *required);
BW_API bw_status BW_CALL bw_function_count(bw_program program, uint32_t kind,
    size_t *count);
BW_API bw_status BW_CALL bw_function_at(bw_program program, uint32_t kind,
    size_t index, bw_function *function);
BW_API bw_status BW_CALL bw_function_signature(bw_program program,
    bw_function function, size_t *arity, bw_type *result);
BW_API bw_status BW_CALL bw_function_parameter(bw_program program,
    bw_function function, size_t index, bw_type *parameter);
BW_API bw_status BW_CALL bw_function_name(bw_program program, bw_function function,
    uint32_t component, uint8_t *buffer, size_t capacity, size_t *required);

BW_API bw_status BW_CALL bw_runtime_create(bw_program program,
    const bw_binding *bindings, size_t count, bw_output_callback output,
    void *output_data, bw_runtime *runtime);
BW_API bw_status BW_CALL bw_runtime_state(bw_runtime runtime, uint32_t *state);
BW_API bw_status BW_CALL bw_runtime_close(bw_runtime runtime);
BW_API bw_status BW_CALL bw_invoke_main(bw_runtime runtime);
BW_API bw_status BW_CALL bw_invoke(bw_runtime runtime, bw_function function,
    const bw_value *arguments, size_t count, bw_value *result);

/* The scope is a runtime or a live callback context. Strings use their own
 * operations. Scalar bits are zero for Unit, 0 or 1 for Bool, sign-extended
 * through 64 bits for signed integers, zero-extended for unsigned integers,
 * and IEEE 754 bits for floats (low 32 bits for Float32, upper bits zero).
 * Use memcpy in C/C++ when transferring native float representations.
 * An optional payload operation returns a new value token, or zero for null.
 * BW_FOREIGN cookie reads require an unwrapped resource value. */
BW_API bw_status BW_CALL bw_value_scalar(uint64_t scope, uint32_t kind,
    uint64_t bits, bw_value *value);
BW_API bw_status BW_CALL bw_value_read_scalar(uint64_t scope, bw_value value,
    uint32_t *kind, uint64_t *bits);
BW_API bw_status BW_CALL bw_value_string(uint64_t scope, const uint8_t *bytes,
    size_t length, bw_value *value);
BW_API bw_status BW_CALL bw_value_copy_string(uint64_t scope, bw_value value,
    uint8_t *buffer, size_t capacity, size_t *required);
BW_API bw_status BW_CALL bw_value_optional(uint64_t scope, bw_type type,
    bw_value payload, bw_value *value);
BW_API bw_status BW_CALL bw_value_payload(uint64_t scope, bw_value optional,
    bw_value *payload);
BW_API bw_status BW_CALL bw_value_type(uint64_t scope, bw_value value, bw_type *type);
BW_API bw_status BW_CALL bw_value_retain(bw_runtime runtime, bw_value value,
    bw_value *retained);
BW_API bw_status BW_CALL bw_value_release(bw_runtime runtime, bw_value value);
BW_API bw_status BW_CALL bw_resource_issue(uint64_t scope, bw_type type,
    uint64_t cookie, bw_resource *resource, bw_value *value);
BW_API bw_status BW_CALL bw_resource_revoke(bw_runtime runtime, bw_resource resource);
BW_API bw_status BW_CALL bw_resource_cookie(uint64_t scope, bw_value value,
    uint64_t *cookie);

/* A callback can supply its own error text before returning a nonzero status.
 * Error copies read the last ABI operation on the owner thread without clearing
 * it. Dependent ABI operations in a callback do not replace its explicit error. */
BW_API bw_status BW_CALL bw_context_error(bw_context context, const uint8_t *bytes,
    size_t length);
BW_API bw_status BW_CALL bw_diagnostic_copy(uint8_t *buffer, size_t capacity,
    size_t *required);

#ifdef __cplusplus
}
#endif
#endif
