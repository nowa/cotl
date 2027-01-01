/* A program that has cotl inside, as `cotl.h` says it is used: a game with a host, files, runs
 * and rules. Each thing that is wrong ends it with the line that found it.
 *
 * `cotl run tasks.cotl c_interface` builds it as C and as C++ and runs it. It is a guide as well:
 * what it does not free, AddressSanitizer and Valgrind tell of. */

#include "cotl.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef char sixteen_bytes[sizeof(cotl_value) == 16 ? 1 : -1];
typedef char value_at_eight[offsetof(cotl_value, i) == 8 ? 1 : -1];

#define HOLDS(what) holds((what) != 0, #what, __LINE__)

static void holds(int is, const char *what, int line) {
    if (!is) {
        fprintf(stderr, "line %d: %s\n", line, what);
        exit(1);
    }
}

/* A text of C with its length. */
#define OF(text) (text), (sizeof(text) - 1)

/* Gives the value back, and says whether it was this, as JSON writes it. */
static int was(const cotl_host *host, cotl_value *value, const char *json) {
    cotl_value written = cotl_none();
    size_t len = 0;
    const char *text;
    int is;
    HOLDS(cotl_to_json(host, value, &written) == COTL_DONE);
    text = cotl_text_of(&written, &len);
    is = len == strlen(json) && memcmp(text, json, len) == 0;
    if (!is) {
        fprintf(stderr, "%.*s\nand not\n%s\n", (int)len, text, json);
    }
    cotl_drop(&written);
    cotl_drop(value);
    return is;
}

/* Shows what a call gave that was to be done, and says whether it was. */
static int was_done(const cotl_host *host, int is, const cotl_value *out) {
    cotl_value written = cotl_none();
    size_t len = 0;
    const char *text;
    if (is != COTL_DONE && cotl_to_json(host, out, &written) == COTL_DONE) {
        text = cotl_text_of(&written, &len);
        fprintf(stderr, "%d: %.*s\n", is, (int)len, text);
        cotl_drop(&written);
    }
    return is == COTL_DONE;
}

/* ---- The game ------------------------------------------------------------------------ */

typedef struct {
    int64_t hp;
    int shown;
    int64_t won; /* the kept value `won` */
    int keeps;   /* whether one was kept */
} game;

static const char PLACE[] =
    "{\"place\": \"table\", \"level\": 2, \"packs\": [\"game\", \"clock\"], \"keeps\": true,"
    " \"units\": 1000000, \"calls\": 1000, \"parallel\": 4}";

static const char PACK[] =
    "{\"pack\": \"game\", \"version\": 1,"
    " \"facts\": [{\"name\": \"hp\", \"type\": {\"type\": \"integer\"}}],"
    " \"actions\": ["
    "  {\"name\": \"hp.add\", \"main\": \"n\", \"params\": {\"type\": \"object\","
    "   \"properties\": {\"n\": {\"type\": \"integer\"}}, \"required\": [\"n\"]},"
    "   \"gives\": {\"type\": \"integer\"}},"
    "  {\"name\": \"show\", \"main\": \"text\", \"params\": {\"type\": \"object\","
    "   \"properties\": {\"text\": {\"type\": \"string\"}, \"loud\": {\"type\": \"boolean\"}}}},"
    "  {\"name\": \"pick\", \"main\": \"of\", \"params\": {\"type\": \"object\","
    "   \"properties\": {\"of\": {\"type\": \"array\"}}}}],"
    " \"events\": [{\"name\": \"played\", \"fields\": {\"type\": \"object\","
    "   \"properties\": {\"card\": {\"type\": \"string\"}}}}]}";

static int hp(const cotl_call *call, const cotl_value *args, size_t count, cotl_value *out) {
    (void)args;
    (void)count;
    *out = cotl_int(((game *)call->user)->hp);
    return COTL_DONE;
}

static int hp_add(const cotl_call *call, const cotl_value *args, size_t count, cotl_value *out) {
    game *g = (game *)call->user;
    HOLDS(count == 1 && args[0].kind == COTL_INT);
    if (args[0].i > 100) {
        return cotl_failure(OF("too_much"), OF("at most 100 at a time"), 1, out);
    }
    g->hp += args[0].i;
    *out = cotl_int(g->hp);
    return COTL_DONE;
}

static int show(const cotl_call *call, const cotl_value *args, size_t count, cotl_value *out) {
    game *g = (game *)call->user;
    size_t len = 0;
    const char *name = cotl_call_name(call, &len);
    (void)out;
    HOLDS(count == 2 && args[0].kind == COTL_TEXT && args[1].kind == COTL_NONE);
    HOLDS(cotl_call_given(call, 0) && !cotl_call_given(call, 1) && !cotl_call_given(call, 2));
    HOLDS(len == 4 && memcmp(name, "show", 4) == 0);
    HOLDS(call->fn_user == (const void *)PLACE && cotl_call_line(call) > 0);
    HOLDS(cotl_text_of(&args[0], &len) != NULL && len > 0);
    g->shown += 1;
    return COTL_DONE;
}

static int kept(void *user, void *fn_user, const char *file, size_t file_len, const char *name,
                size_t name_len, cotl_value *out) {
    game *g = (game *)user;
    (void)fn_user;
    HOLDS(file_len == 9 && memcmp(file, "main.cotl", 9) == 0);
    HOLDS(name_len == 3 && memcmp(name, "won", 3) == 0);
    if (!g->keeps) {
        return COTL_NOTHING;
    }
    *out = cotl_int(g->won);
    return COTL_DONE;
}

static int keep(void *user, void *fn_user, const char *file, size_t file_len, const char *name,
                size_t name_len, const cotl_value *value, cotl_value *out) {
    game *g = (game *)user;
    (void)fn_user, (void)file, (void)file_len, (void)name, (void)name_len, (void)out;
    g->won = value->i;
    g->keeps = 1;
    return COTL_DONE;
}

static int32_t hour_ahead(void *fn_user, int64_t time_us) {
    (void)fn_user, (void)time_us;
    return 3600;
}

static cotl_host *table(void) {
    cotl_host *host = NULL;
    cotl_value out = cotl_none();
    const char *clock;
    size_t len = 0;
    HOLDS(cotl_host_new(PLACE, sizeof(PLACE) - 1, &host, &out) == COTL_DONE);
    HOLDS(cotl_host_pack(host, PACK, sizeof(PACK) - 1, &out) == COTL_DONE);
    clock = cotl_clock_pack(&len);
    HOLDS(cotl_host_pack(host, clock, len, &out) == COTL_DONE);
    HOLDS(cotl_host_fn(host, OF("hp"), hp, NULL, &out) == COTL_DONE);
    HOLDS(cotl_host_fn(host, OF("hp.add"), hp_add, NULL, &out) == COTL_DONE);
    HOLDS(cotl_host_fn(host, OF("show"), show, (void *)PLACE, &out) == COTL_DONE);
    HOLDS(cotl_host_zone(host, hour_ahead, NULL) == COTL_DONE);
    HOLDS(cotl_host_keeps(host, kept, keep, NULL) == COTL_DONE);
    HOLDS(cotl_host_ready(host, &out) == COTL_DONE);
    return host;
}

/* ---- Values --------------------------------------------------------------------------- */

static void values(const cotl_host *host) {
    cotl_value list = cotl_none(), record = cotl_none(), text = cotl_none(), out = cotl_none();
    cotl_value two[2];
    const char *name = NULL;
    size_t len = 0;
    int equal = 7;
    two[0] = cotl_num(1.5);
    two[1] = cotl_bool(3);
    HOLDS(cotl_list(two, 2, &list) == COTL_DONE && cotl_len(&list) == 2);
    HOLDS(cotl_text(OF("ace"), &text) == COTL_DONE && cotl_len(&text) == 3);
    HOLDS(cotl_list_add(&list, &text) == COTL_DONE);
    HOLDS(cotl_record(&record) == COTL_DONE);
    HOLDS(cotl_record_set(&record, OF("cards"), &list) == COTL_DONE);
    HOLDS(cotl_record_set(&record, OF("of"), &text) == COTL_DONE);
    HOLDS(cotl_get(&record, OF("cards"), &out) == COTL_DONE && out.kind == COTL_LIST);
    HOLDS(cotl_equals(&out, &list, &equal, NULL) == COTL_DONE && equal == 1);
    HOLDS(cotl_drop(&out) == COTL_DONE && out.kind == COTL_NONE);
    HOLDS(cotl_drop(&out) == COTL_DONE);
    HOLDS(cotl_at(&list, 2, &out) == COTL_DONE && cotl_text_of(&out, &len) != NULL);
    cotl_drop(&out);
    HOLDS(cotl_at(&list, 3, &out) == COTL_MISUSE && out.kind == COTL_RECORD);
    cotl_drop(&out);
    HOLDS(cotl_field(&record, 1, &name, &len, &out) == COTL_DONE);
    HOLDS(len == 2 && memcmp(name, "of", 2) == 0);
    cotl_drop(&out);
    HOLDS(cotl_clone(&record, &out) == COTL_DONE);
    cotl_drop(&record);
    cotl_drop(&list);
    cotl_drop(&text);
    HOLDS(was(host, &out, "{\"cards\": [1.5, true, \"ace\"], \"of\": \"ace\"}"));
    HOLDS(cotl_text("\xff", 1, &out) == COTL_MISUSE);
    cotl_drop(&out);
    HOLDS(cotl_bytes("\xff", 1, &out) == COTL_DONE && cotl_bytes_of(&out, &len)[0] == 255);
    cotl_drop(&out);
    HOLDS(cotl_from_json(host, OF("{\"a\": [1, "), &out) == COTL_FAILED);
    cotl_drop(&out);
#ifdef COTL_TRIES_A_FAULT
    /* A build of the library for this test: it has a defect where it reads this text. */
    HOLDS(cotl_from_json(host, OF("a defect"), &out) == COTL_FAULT);
    cotl_drop(&out);
    HOLDS(cotl_from_json(host, OF("[1]"), &out) == COTL_DONE);
    cotl_drop(&out);
#endif
}

/* ---- A file and its runs ------------------------------------------------------------------ */

static const char LIBRARY[] = "fn twice(n) = n * 2\n";

static int opens(void *user, const char *from, size_t from_len, const char *path, size_t path_len,
                 cotl_value *out) {
    cotl_value text = cotl_none();
    (void)user, (void)from, (void)from_len;
    if (path_len != 8 || memcmp(path, "lib.cotl", 8) != 0) {
        return cotl_failure(OF("not_there"), OF("no such file"), 1, out);
    }
    HOLDS(cotl_record(out) == COTL_DONE);
    HOLDS(cotl_text(path, path_len, &text) == COTL_DONE);
    HOLDS(cotl_record_set(out, OF("name"), &text) == COTL_DONE);
    cotl_drop(&text);
    HOLDS(cotl_text(OF(LIBRARY), &text) == COTL_DONE);
    HOLDS(cotl_record_set(out, OF("text"), &text) == COTL_DONE);
    cotl_drop(&text);
    return COTL_DONE;
}

static const char MAIN[] =
    "use \"lib.cotl\" as lib\n"
    "\n"
    "keep won = 0\n"
    "\n"
    "action main(n: int) {\n"
    "  defer { show \"end\" }\n"
    "  hp.add lib.twice(n) as now\n"
    "  pick [\"a\", \"b\"] as card\n"
    "  wait 2s\n"
    "  set won += 1\n"
    "  return {now: now, card: card, hp: hp}\n"
    "}\n"
    "\n"
    "action much() {\n"
    "  hp.add 101 else { return failed.code }\n"
    "}\n"
    "\n"
    "action on_and_on() { for x in range(1_000_000_000) { } }\n"
    "\n"
    "let all = hp + 1\n"
    "\n"
    "example lib.twice(2) gives 4\n";

/* Takes the run on to its end. */
static int goes(cotl_run **run, const cotl_file *file, game *g, cotl_value *out) {
    int is = cotl_run_go(*run, g, 0, COTL_NOTHING, NULL, out);
    for (;;) {
        uint32_t id = cotl_need_id(*run);
        if (is == COTL_NEEDS_CALL) {
            size_t count = 0, len = 0;
            const cotl_value *args = cotl_need_args(*run, &count);
            cotl_value card = cotl_none();
            HOLDS(memcmp(cotl_need_name(*run, &len), "pick", 4) == 0 && len == 4);
            HOLDS(count == 1 && cotl_at(&args[0], 1, &card) == COTL_DONE);
            is = cotl_run_go(*run, g, id, COTL_GAVE, &card, out);
            cotl_drop(&card);
        } else if (is == COTL_NEEDS_WAIT) {
            /* The program ends here, and another goes on with what this one put away. */
            cotl_value saved = cotl_none();
            size_t len = 0;
            const char *text;
            HOLDS(cotl_need_time(*run) == 2000000);
            HOLDS(cotl_run_go(*run, g, id + 1, COTL_GO, NULL, out) == COTL_MISUSE);
            cotl_drop(out);
            HOLDS(cotl_run_save(*run, &saved) == COTL_DONE);
            HOLDS(cotl_run_free(*run) == COTL_DONE);
            *run = NULL;
            text = cotl_text_of(&saved, &len);
            HOLDS(cotl_run_resume(file, text, len, run, out) == COTL_NEEDS_WAIT);
            cotl_drop(&saved);
            is = cotl_run_go(*run, g, cotl_need_id(*run), COTL_GO, NULL, out);
        } else {
            return is;
        }
    }
}

static void runs(const cotl_host *host) {
    cotl_file *file = NULL;
    cotl_run *run = NULL;
    cotl_stop *stop = NULL, *other = NULL;
    cotl_value out = cotl_none(), args = cotl_none(), three = cotl_int(3);
    game g = {0, 0, 0, 0};

    HOLDS(cotl_file_load(host, OF("main.cotl"), OF("action main() { hp.ad 1 }\n"), NULL, NULL,
                         &file, &out) == COTL_FINDINGS);
    HOLDS(file == NULL && out.kind == COTL_LIST && cotl_len(&out) == 1);
    cotl_drop(&out);
    HOLDS(was_done(
        host, cotl_file_load(host, OF("main.cotl"), OF(MAIN), opens, NULL, &file, &out), &out));
    cotl_drop(&out);
    HOLDS(cotl_file_examples(file, &out) == COTL_DONE);
    cotl_drop(&out);
    HOLDS(cotl_file_effects(file, &out) == COTL_DONE && cotl_len(&out) > 0);
    cotl_drop(&out);
    g.hp = 4;
    HOLDS(cotl_file_compute(file, OF("all"), &g, NULL, &out) == COTL_DONE && out.i == 5);
    g.hp = 0;

    HOLDS(cotl_record(&args) == COTL_DONE);
    HOLDS(cotl_record_set(&args, OF("n"), &three) == COTL_DONE);
    HOLDS(cotl_run_start(file, OF("main"), &args, &run, &out) == COTL_DONE);
    cotl_drop(&args);
    HOLDS(goes(&run, file, &g, &out) == COTL_DONE);
    HOLDS(was(host, &out, "{\"now\": 6, \"card\": \"b\", \"hp\": 6}"));
    HOLDS(g.hp == 6 && g.shown == 1 && g.won == 1);
    HOLDS(cotl_run_calls(run) >= 1 && cotl_run_units(run) > 0);
    HOLDS(cotl_run_free(run) == COTL_DONE);

    HOLDS(cotl_run_start(file, OF("much"), NULL, &run, &out) == COTL_DONE);
    HOLDS(goes(&run, file, &g, &out) == COTL_DONE);
    HOLDS(was(host, &out, "\"too_much\""));
    HOLDS(cotl_run_free(run) == COTL_DONE);

    /* A run that is ended by the host does its deferred steps. */
    HOLDS(cotl_run_start(file, OF("main"), NULL, &run, &out) == COTL_DONE);
    HOLDS(cotl_run_go(run, &g, 0, COTL_NOTHING, NULL, &out) == COTL_FAILED);
    cotl_drop(&out);
    HOLDS(cotl_run_free(run) == COTL_DONE);

    /* A word that stands when a run is asked to go on: another thread says it as well. */
    HOLDS(cotl_stop_new(&stop) == COTL_DONE && cotl_stop_share(stop, &other) == COTL_DONE);
    HOLDS(cotl_run_start(file, OF("on_and_on"), NULL, &run, &out) == COTL_DONE);
    HOLDS(cotl_run_stop_at(run, stop) == COTL_DONE && cotl_stop_free(stop) == COTL_DONE);
    HOLDS(cotl_stop_set(other) == COTL_DONE && cotl_stop_free(other) == COTL_DONE);
    HOLDS(cotl_run_go(run, &g, 0, COTL_NOTHING, NULL, &out) == COTL_FAILED);
    cotl_drop(&out);

    HOLDS(cotl_host_free((cotl_host *)host) == COTL_MISUSE);
    HOLDS(cotl_file_free(file) == COTL_DONE);
    HOLDS(cotl_run_free(run) == COTL_DONE);
}

/* ---- Rules ------------------------------------------------------------------------------ */

static const char RULES[] =
    "keep n = 0\n"
    "\n"
    "on played {\n"
    "  hp.add 1\n"
    "  set n += 1\n"
    "  pick [event.card, f\"{n}\"] as what\n"
    "  show what\n"
    "}\n";

/* Whether this field of a record is this text. */
static int is_text(const cotl_value *record, const char *field, const char *text) {
    cotl_value value = cotl_none();
    size_t len = 0;
    const char *held;
    int is;
    HOLDS(cotl_get(record, field, strlen(field), &value) == COTL_DONE);
    held = cotl_text_of(&value, &len);
    is = held != NULL && len == strlen(text) && memcmp(held, text, len) == 0;
    cotl_drop(&value);
    return is;
}

static cotl_value files_with(const cotl_value *state) {
    cotl_value files = cotl_none(), file = cotl_none(), text = cotl_none();
    HOLDS(cotl_record(&file) == COTL_DONE && cotl_text(OF("house.cotl"), &text) == COTL_DONE);
    HOLDS(cotl_record_set(&file, OF("name"), &text) == COTL_DONE);
    cotl_drop(&text);
    HOLDS(cotl_text(OF(RULES), &text) == COTL_DONE);
    HOLDS(cotl_record_set(&file, OF("text"), &text) == COTL_DONE);
    cotl_drop(&text);
    HOLDS(cotl_record_set(&file, OF("state"), state) == COTL_DONE);
    HOLDS(cotl_list(&file, 1, &files) == COTL_DONE);
    cotl_drop(&file);
    return files;
}

/* Plays one card, and keeps the state that comes of it. */
static void plays(cotl_rules *rules, const cotl_host *host, game *g, cotl_value *state) {
    cotl_now now = {1000000, 1777622400000000};
    cotl_value event = cotl_none(), out = cotl_none();
    int ended = 0, is;
    HOLDS(cotl_from_json(host, OF("{\"name\": \"played\", \"fields\": {\"card\": \"ace\"}}"),
                         &event) == COTL_DONE);
    HOLDS(cotl_rules_event(rules, &event, &now, &out) == COTL_DONE && out.i == 0);
    cotl_drop(&event);
    while ((is = cotl_rules_next(rules, g, &out)) == COTL_DONE) {
        if (is_text(&out, "kind", "keep")) {
            cotl_drop(state);
            HOLDS(cotl_get(&out, OF("state"), state) == COTL_DONE && state->kind == COTL_BYTES);
        } else if (is_text(&out, "kind", "call")) {
            cotl_value number = cotl_none(), with = cotl_none(), of = cotl_none(),
                       last = cotl_none();
            HOLDS(is_text(&out, "do", "pick"));
            HOLDS(cotl_get(&out, OF("call"), &number) == COTL_DONE);
            HOLDS(cotl_get(&out, OF("with"), &with) == COTL_DONE);
            HOLDS(cotl_get(&with, OF("of"), &of) == COTL_DONE);
            HOLDS(cotl_at(&of, 1, &last) == COTL_DONE);
            HOLDS(cotl_rules_answer(rules, (uint64_t)number.i, COTL_GAVE, &last, &now) ==
                  COTL_DONE);
            cotl_drop(&with);
            cotl_drop(&of);
            cotl_drop(&last);
        } else if (is_text(&out, "kind", "ended")) {
            HOLDS(is_text(&out, "how", "done"));
            ended += 1;
        } else {
            HOLDS(is_text(&out, "kind", "began"));
        }
        cotl_drop(&out);
    }
    HOLDS(is == COTL_NOTHING && ended == 1);
}

static void house(const cotl_host *host) {
    cotl_now now = {0, 1777622400000000};
    cotl_value out = cotl_none(), state = cotl_none();
    game g = {0, 0, 0, 0};
    int start;
    for (start = 1; start <= 2; start++) {
        cotl_rules *rules = NULL;
        cotl_value files = files_with(&state);
        int64_t at = 0;
        HOLDS(was_done(
            host, cotl_rules_new(host, &files, NULL, NULL, NULL, &now, &rules, &out), &out));
        cotl_drop(&files);
        HOLDS(cotl_rules_list(rules, &out) == COTL_DONE && cotl_len(&out) == 1);
        cotl_drop(&out);
        plays(rules, host, &g, &state);
        HOLDS(g.hp == start && g.shown == start);
        HOLDS(cotl_rules_wake(rules, &at) == 0);
        HOLDS(cotl_rules_end(rules, 1, &now) == COTL_DONE);
        HOLDS(cotl_rules_next(rules, &g, &out) == COTL_NOTHING && cotl_rules_over(rules) == 1);
        HOLDS(cotl_rules_free(rules) == COTL_DONE);
    }
    cotl_drop(&state);
}

int main(void) {
    cotl_host *host = table();
    values(host);
    runs(host);
    house(host);
    HOLDS(cotl_host_free(host) == COTL_DONE);
    printf("cotl %s in %s\n", cotl_version(),
#ifdef __cplusplus
           "C++"
#else
           "C"
#endif
    );
    return 0;
}
