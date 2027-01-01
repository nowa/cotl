/* cotl.h: cotl inside a program that is not written in Rust.
 *
 * https://cotl.dev/design/c/ begins with a whole program. Licensed as cotl is, under MIT or
 * Apache-2.0.
 *
 * It is read as C11 or later and as C++11 or later: a cotl_value has a union without a name.
 *
 * Four rules hold everywhere:
 *
 * 1. What goes through a pointer to const is lent, to a function and by a function. Who is
 *    lent it neither drops it nor keeps it.
 * 2. What is written through `out` belongs to who gets it, and cotl_drop gives it back. A
 *    function does not look at what stood there. `out` may be NULL.
 * 3. A function gives one of the numbers below, and no number has two meanings. Those that
 *    only look something up give it directly: a length, a line, a number, or 1 or 0. With
 *    COTL_MISUSE nothing was done, and what the function was about is as it was.
 * 4. A host that is ready and a cotl_stop may be used by several threads at once. A file, a run
 *    and rules stay on the thread that made them, and give COTL_MISUSE on another. A value does
 *    not know its thread, so this mistake is not seen: between threads it goes as JSON.
 */
#ifndef COTL_H
#define COTL_H

#include <stddef.h>
#include <stdint.h>

#define COTL_VERSION_MAJOR 0
#define COTL_VERSION_MINOR 2
#define COTL_VERSION_PATCH 6

#if defined(_WIN32) && !defined(COTL_STATIC)
#  ifdef COTL_BUILDS
#    define COTL_API __declspec(dllexport)
#  else
#    define COTL_API __declspec(dllimport)
#  endif
#elif defined(__GNUC__) && !defined(COTL_STATIC)
#  define COTL_API __attribute__((visibility("default")))
#else
#  define COTL_API
#endif

#ifdef __cplusplus
extern "C" {
#endif

/* ---- What a function gives ---------------------------------------------------------- */

enum {
    COTL_DONE = 0,     /* done; of a run: it has ended, and `out` has what it gave */
    COTL_FAILED = 1,   /* a run or a value failed; `out` has the failure */
    COTL_FINDINGS = 2, /* a file has errors; `out` has the findings */
    COTL_MISUSE = 3,   /* the library was used wrongly; `out` says how */
    COTL_FAULT = 4,    /* a defect of the library; its object can only be freed */
    COTL_LATER = 5,    /* of a function of the host: the run is to stop here */
    COTL_STOPPED = 6,  /* the host ended the run, and its deferred steps are done */

    /* What a run needs before it goes on. */
    COTL_NEEDS_CALL = 16,    /* an action of a pack */
    COTL_NEEDS_WAIT = 17,    /* a time to pass */
    COTL_NEEDS_UNTIL = 18,   /* a fact to change, or the limit to pass */
    COTL_NEEDS_NEXT = 19,    /* the next element of a stream */
    COTL_NEEDS_CLOSE = 20,   /* a stream to be let go */
    COTL_NEEDS_ANSWERS = 21, /* an answer to what it asked before */

    /* What the host answers, beside COTL_FAILED. */
    COTL_NOTHING = 32,  /* no answer: the run begins, or others of its calls may ask */
    COTL_GAVE = 33,     /* what the action gave, or the next element */
    COTL_GO = 34,       /* the time has passed, a fact has changed, the stream is let go */
    COTL_AT_LIMIT = 35, /* the limit of a `wait until` has passed */
    COTL_ENDED = 36     /* the stream has ended */
};

/* ---- Values ------------------------------------------------------------------------- */

enum {
    COTL_NONE = 0,
    COTL_BOOL = 1,
    COTL_INT = 2,
    COTL_NUM = 3,
    COTL_DURATION = 4,
    COTL_TIME = 5,
    COTL_TEXT = 6,
    COTL_BYTES = 7,
    COTL_LIST = 8,
    COTL_RECORD = 9
};

/* 16 bytes on every system. One of zeros is `none`. */
typedef struct cotl_value {
    uint32_t kind;
    uint32_t _internal; /* whether what is held is owned or lent */
    union {
        int64_t i;       /* bool, 0 or 1; int; duration and time, in microseconds */
        double n;        /* num */
        uint64_t _held;  /* text, bytes, list, record */
    };
} cotl_value;

/* These six kinds hold nothing: made and read without a call, and copied as a structure. */
static inline cotl_value cotl_make_(uint32_t kind, int64_t i) {
    cotl_value value;
    value.kind = kind;
    value._internal = 0;
    value.i = i;
    return value;
}
static inline cotl_value cotl_none(void) { return cotl_make_(COTL_NONE, 0); }
static inline cotl_value cotl_bool(int b) { return cotl_make_(COTL_BOOL, b != 0); }
static inline cotl_value cotl_int(int64_t i) { return cotl_make_(COTL_INT, i); }
static inline cotl_value cotl_duration(int64_t us) { return cotl_make_(COTL_DURATION, us); }
static inline cotl_value cotl_time(int64_t us) { return cotl_make_(COTL_TIME, us); }
static inline cotl_value cotl_num(double n) {
    cotl_value value = cotl_make_(COTL_NUM, 0);
    value.n = n;
    return value;
}

/* The other four are made and read by calls. A list and a record take their own hold of what
 * is put into them. */
COTL_API int cotl_text(const char *utf8, size_t len, cotl_value *out);
COTL_API int cotl_bytes(const void *bytes, size_t len, cotl_value *out);
COTL_API int cotl_list(const cotl_value *items, size_t count, cotl_value *out);
COTL_API int cotl_list_add(cotl_value *list, const cotl_value *item);
COTL_API int cotl_record(cotl_value *out); /* an empty one */
COTL_API int cotl_record_set(cotl_value *record, const char *name, size_t len,
                             const cotl_value *value);

/* Lent for as long as the value stands. NULL for another kind. No zero stands behind it. */
COTL_API const char *cotl_text_of(const cotl_value *text, size_t *len);
COTL_API const uint8_t *cotl_bytes_of(const cotl_value *bytes, size_t *len);

/* The elements of a list, the fields of a record, the bytes of a text or of bytes. */
COTL_API size_t cotl_len(const cotl_value *value);
COTL_API int cotl_at(const cotl_value *list, size_t at, cotl_value *out);
/* A field that is not there is `none`. */
COTL_API int cotl_get(const cotl_value *record, const char *name, size_t len, cotl_value *out);
COTL_API int cotl_field(const cotl_value *record, size_t at, const char **name, size_t *len,
                        cotl_value *out);

COTL_API int cotl_clone(const cotl_value *value, cotl_value *out);
/* Gives back what is held and leaves zeros, so a second time does nothing. */
COTL_API int cotl_drop(cotl_value *value);
/* Writes 1 or 0 to `equal`. Fails with `limit` after 10,000,000 units: a value that holds one
 * list in many places is small in memory and has no end when it is gone through. */
COTL_API int cotl_equals(const cotl_value *one, const cotl_value *other, int *equal,
                         cotl_value *out);

/* A failure as a value, for `out` of a function of the host and for an answer. Gives
 * COTL_FAILED, so that a function of the host can end with it. */
COTL_API int cotl_failure(const char *code, size_t code_len, const char *message,
                          size_t message_len, int is_final, cotl_value *out);

/* ---- A host ------------------------------------------------------------------------- */

typedef struct cotl_host cotl_host;
typedef struct cotl_file cotl_file;
typedef struct cotl_run cotl_run;
typedef struct cotl_rules cotl_rules;
typedef struct cotl_stop cotl_stop;

/* One use of a fact or of an action. More stands behind these two: a copy is no use.
 *
 * A function of the host may load files, compute, and go on with other runs, up to 16 deep: one
 * more fails with `limit`, and the run that was to go on is as it was. It may not use the run,
 * or the rules, that called it, nor free the file that computes. */
typedef struct cotl_call {
    void *user;    /* what cotl_file_compute, cotl_run_go or a function of the rules got */
    void *fn_user; /* what cotl_host_fn got */
} cotl_call;

/* `args` has one value for each parameter that the pack declares, in their order; `none`
 * where one was left out. Gives COTL_DONE, COTL_FAILED, or, for an action, COTL_LATER. Any
 * other number, or a value that is none, leaves a run or rules that can only be freed. */
typedef int (*cotl_fn)(const cotl_call *call, const cotl_value *args, size_t count,
                       cotl_value *out);

/* Of the use that a function of the host was called for. */
COTL_API const char *cotl_call_name(const cotl_call *call, size_t *len);
/* 1 where a step gives the parameter at this place, and 0 where it was left out. Of a fact a
 * parameter that was left out is `none` in the language, so 0 stands for both there. */
COTL_API int cotl_call_given(const cotl_call *call, size_t at);
/* All the arguments as a record, those as well that the pack allows and does not declare. */
COTL_API int cotl_call_named(const cotl_call *call, cotl_value *out);
COTL_API const char *cotl_call_file(const cotl_call *call, size_t *len); /* or NULL */
COTL_API uint32_t cotl_call_line(const cotl_call *call);                 /* or 0 */
COTL_API uint32_t cotl_call_rule(const cotl_call *call);                 /* or 0 */
COTL_API uint64_t cotl_call_run(const cotl_call *call);                  /* or 0 */
COTL_API int cotl_call_deferred(const cotl_call *call);                  /* 1 or 0 */

/* The seconds that the clocks of a zone are ahead of UTC at a moment. */
typedef int32_t (*cotl_zone_fn)(void *fn_user, int64_t time_us);
/* A kept value of a file: the first reads it, with COTL_NOTHING where none was set. The
 * second keeps it, or gives COTL_FAILED with a failure where the host could not. What would
 * pass the `kept` of the place fails with `limit` before the second is called. */
typedef int (*cotl_kept_fn)(void *user, void *fn_user, const char *file, size_t file_len,
                            const char *name, size_t name_len, cotl_value *out);
typedef int (*cotl_keep_fn)(void *user, void *fn_user, const char *file, size_t file_len,
                            const char *name, size_t name_len, const cotl_value *value,
                            cotl_value *out);

COTL_API int cotl_host_new(const char *place_json, size_t len, cotl_host **host,
                           cotl_value *out);
COTL_API int cotl_host_pack(cotl_host *host, const char *pack_json, size_t len,
                            cotl_value *out);
/* The pack `clock`, for a place that mounts it: its events `clock.tick` and `clock.at` are set
 * off by cotl_rules itself. Lent for ever. */
COTL_API const char *cotl_clock_pack(size_t *len);
/* The function of a fact or of an action, or of a family of facts as `var.*`. Where a pack has a
 * fact and an action of one name, both call it, each with its own parameters, and
 * cotl_call_line is 0 for the fact. An action without one is always done later. */
COTL_API int cotl_host_fn(cotl_host *host, const char *name, size_t len, cotl_fn fn,
                          void *fn_user, cotl_value *out);
COTL_API int cotl_host_zone(cotl_host *host, cotl_zone_fn fn, void *fn_user);
COTL_API int cotl_host_keeps(cotl_host *host, cotl_kept_fn kept, cotl_keep_fn keep,
                             void *fn_user);
/* From here on the host does not change, and any thread may use it, so its functions may be
 * called on several at once. COTL_MISUSE names a place or a pack that is wrong, and each fact
 * that has no function. */
COTL_API int cotl_host_ready(cotl_host *host, cotl_value *out);
/* COTL_MISUSE for as long as a file, a run or rules use the host: it is freed last. */
COTL_API int cotl_host_free(cotl_host *host);

/* ---- JSON --------------------------------------------------------------------------- */

COTL_API int cotl_from_json(const cotl_host *host, const char *json, size_t len,
                            cotl_value *out);
COTL_API int cotl_to_json(const cotl_host *host, const cotl_value *value, cotl_value *out);
/* By the schema of a name of the packs: times and bytes are texts in JSON, and become what they
 * are, and texts again. What comes in is the value of a fact, the result of an action or the
 * fields of an event. What goes out is the value of a fact, the arguments of an action or the
 * answer to an event. */
COTL_API int cotl_from_wire(const cotl_host *host, const char *name, size_t len,
                            const cotl_value *value, cotl_value *out);
COTL_API int cotl_to_wire(const cotl_host *host, const char *name, size_t len,
                          const cotl_value *value, cotl_value *out);

/* ---- A word that stops what is going on ----------------------------------------------- */

/* What it was given to keeps a hold of its own, and so does each handle: each is freed by
 * itself, in any order, and stopping and freeing never race. */
COTL_API int cotl_stop_new(cotl_stop **stop);
/* Another handle of the same word, for another thread. */
COTL_API int cotl_stop_share(const cotl_stop *stop, cotl_stop **other);
/* What computes under the word fails with `limit`, which no `else` takes, and its deferred
 * steps are done. The word is taken back by what it ended: set while nothing goes on, it ends
 * what begins next. Of rules it ends a run, and no condition. */
COTL_API int cotl_stop_set(const cotl_stop *stop);
COTL_API int cotl_stop_free(cotl_stop *stop);

/* ---- A file ------------------------------------------------------------------------- */

/* The file that `path` names where `from` writes it: a record with `name` and `text`. */
typedef int (*cotl_open_fn)(void *open_user, const char *from, size_t from_len,
                            const char *path, size_t path_len, cotl_value *out);

/* COTL_DONE with the warnings, or COTL_FINDINGS. `open` may be NULL: no file is used. */
COTL_API int cotl_file_load(const cotl_host *host, const char *name, size_t name_len,
                            const char *text, size_t text_len, cotl_open_fn open,
                            void *open_user, cotl_file **file, cotl_value *out);
/* Computes the examples, which loading does not: COTL_DONE, or COTL_FINDINGS. */
COTL_API int cotl_file_examples(const cotl_file *file, cotl_value *out);
/* What the file may do: the lines of `cotl effects --json` that are of `effect` or `fails`. */
COTL_API int cotl_file_effects(const cotl_file *file, cotl_value *out);
/* A `let` of the file. `stop` may be NULL. */
COTL_API int cotl_file_compute(const cotl_file *file, const char *name, size_t len,
                               void *user, const cotl_stop *stop, cotl_value *out);
/* Its runs need it no more: each has a hold of its own. */
COTL_API int cotl_file_free(cotl_file *file);

/* ---- A run -------------------------------------------------------------------------- */

/* `args` is a record, or NULL. Nothing is done before cotl_run_go. */
COTL_API int cotl_run_start(const cotl_file *file, const char *action, size_t len,
                            const cotl_value *args, cotl_run **run, cotl_value *out);
/* Goes on until the run has ended or needs the host. `id` says what is answered, and is 0 with
 * COTL_NOTHING. An answer to what was not asked, or that does not fit, is COTL_MISUSE, and the
 * right one may still be given. */
COTL_API int cotl_run_go(cotl_run *run, void *user, uint32_t id, int reply,
                         const cotl_value *value, cotl_value *out);
/* Ends the run: its deferred steps are done first, and may need the host. What it asked before
 * is given up, but for a call of a deferred step that it was in already. */
COTL_API int cotl_run_end(cotl_run *run, void *user, cotl_value *out);
COTL_API int cotl_run_stop_at(cotl_run *run, const cotl_stop *stop);
COTL_API int cotl_run_free(cotl_run *run);

/* Of what the run needs, until the next cotl_run_go or cotl_run_end. */
COTL_API uint32_t cotl_need_id(const cotl_run *run);
COTL_API const char *cotl_need_name(const cotl_run *run, size_t *len);
COTL_API const cotl_value *cotl_need_args(const cotl_run *run, size_t *count);
COTL_API int cotl_need_named(const cotl_run *run, cotl_value *out);
COTL_API uint32_t cotl_need_stream(const cotl_run *run);
COTL_API int64_t cotl_need_time(const cotl_run *run); /* microseconds */

COTL_API uint64_t cotl_run_units(const cotl_run *run);
COTL_API uint64_t cotl_run_calls(const cotl_run *run);

/* A run that waits, as a text to put away, and made again from it. cotl_run_save gives
 * COTL_FAILED, with the reason, where the run cannot be put away. cotl_run_resume gives what the
 * run waits for, as cotl_run_go does, and nothing is asked a second time. It fails with
 * `refused` where the file, or one that it uses, is another by now. */
COTL_API int cotl_run_save(const cotl_run *run, cotl_value *out);
COTL_API int cotl_run_resume(const cotl_file *file, const char *saved, size_t len,
                             cotl_run **run, cotl_value *out);

/* ---- Rules -------------------------------------------------------------------------- */

/* When something happened: the time that has passed since a moment of the host's choice,
 * with the time that the machine slept, and the time of the wall. */
typedef struct cotl_now {
    int64_t passed_us;
    int64_t wall_us;
} cotl_now;

/* `files` is a list of records with `name`, `text` and, where one was kept, `state`, which is
 * bytes. `stop` may be NULL. COTL_DONE, COTL_FINDINGS, or COTL_FAILED with `bad_input` where a
 * state is broken. */
COTL_API int cotl_rules_new(const cotl_host *host, const cotl_value *files,
                            cotl_open_fn open, void *open_user, const cotl_stop *stop,
                            const cotl_now *now, cotl_rules **rules, cotl_value *out);

/* The rules, in order: records with `number`, from 1, `file`, `line`, `head`, and `events`,
 * each with its `name` and, as "ctrl+s" in `on key "ctrl+s"`, what was `asked`. */
COTL_API int cotl_rules_list(const cotl_rules *rules, cotl_value *out);

/* `event` is a record with `name` and, where they are said: `fields`; `id`, any value, which
 * comes back with the answer and with the runs; `awaited`, whether someone waits for the
 * answer; and `rules`, the numbers of those that it is for. Without `rules` it is for each
 * rule that names it: which ones fit what they ask for is the host's to say. */
COTL_API int cotl_rules_event(cotl_rules *rules, const cotl_value *event,
                              const cotl_now *now, cotl_value *out);
/* The answer to the event of this `id` is not needed any more. Writes 1 to `was` where one
 * waited, and 0 where it was answered by then. */
COTL_API int cotl_rules_cancel(cotl_rules *rules, const cotl_value *id, const cotl_now *now,
                               int *was);
COTL_API int cotl_rules_changed(cotl_rules *rules, const cotl_now *now);
COTL_API int cotl_rules_time(cotl_rules *rules, const cotl_now *now);

/* `start` is a record with `file`, `action` and, where they are said, `args` and `id`. */
COTL_API int cotl_rules_start(cotl_rules *rules, const cotl_value *start,
                              const cotl_now *now, uint64_t *run, cotl_value *out);
COTL_API int cotl_rules_stop(cotl_rules *rules, uint64_t run, const cotl_now *now);

/* Answers a `call` or a `next`: COTL_GAVE, COTL_FAILED or COTL_ENDED. An answer to what was
 * given up by then is passed over. */
COTL_API int cotl_rules_answer(cotl_rules *rules, uint64_t number, int reply,
                               const cotl_value *value, const cotl_now *now);
/* The next thing to do, a record with its `kind`, in order; COTL_NOTHING after the last. A
 * field that says nothing is not there:
 *
 *   keep                file, state: put the state away before the next one is taken
 *   call                call, run, do, with, file, line, deferred
 *   open                stream, run, name, args: a stream begins
 *   next                call, stream: its next element is asked for
 *   close               stream: it is let go
 *   give_up             call: no answer to it is needed any more
 *   answer              event, name, answer, with, and how many were busy, failed or late
 *   began               run, rule, event, id, goes_on
 *   ended               run, rule, how (done, failed, stands or stopped), gives, failure
 *   condition_failed    rule, event, failure
 *   not_set_off         rule, event, why
 *   circles             rule, elements: rules that set one another off without an end
 *   overfull            rule, most: its queue was full
 *   let_go              file, line, why, id: a run of a state that does not go on
 *
 * A later version may have more kinds: pass over one that you do not know. */
COTL_API int cotl_rules_next(cotl_rules *rules, void *user, cotl_value *out);
/* The host could not keep the state of this file, which cotl_rules_next gave. What the run was
 * to do behind it fails with `refused`, and the state is given once more. */
COTL_API int cotl_rules_not_kept(cotl_rules *rules, const char *file, size_t len);
/* 1 where there is a time to come back at, and it. */
COTL_API int cotl_rules_wake(const cotl_rules *rules, int64_t *passed_us);
/* Ends the runs, or leaves those that are kept for the next start. Their deferred steps are
 * still done: the host goes on with cotl_rules_next, and answers, until cotl_rules_over. */
COTL_API int cotl_rules_end(cotl_rules *rules, int leaves_kept, const cotl_now *now);
/* 1 where the rules were ended and no run goes on, after cotl_rules_next gave COTL_NOTHING. */
COTL_API int cotl_rules_over(const cotl_rules *rules);
COTL_API int cotl_rules_free(cotl_rules *rules);

/* ---- The library -------------------------------------------------------------------- */

/* "0.2.4". Ends with a zero. */
COTL_API const char *cotl_version(void);

#ifdef __cplusplus
}
#endif

#endif
