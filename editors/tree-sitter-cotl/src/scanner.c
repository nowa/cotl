// The scanner of the grammar of cotl: what the grammar cannot tell by the token
// that comes next (RFC 0017, "The language: its text", under "Lines" and "Words
// that are read by their place").
//
// It gives three tokens of no length, and never a word or a mark:
//
// - `_end`, where the end of a line ends an item, a step or a `let` at the head of a
//   value: where the grammar can take an end and the next line that holds something
//   does not go on with the line above;
// - `_each_ahead` and `_search_ahead`, before `each`, and before `any`, `all`,
//   `count` and `first`, where a name and `in` follow the word;
// - `_until_ahead`, before `until`, where something follows the word on its line.
//
// After such a token the grammar takes the word as a word of the language. Without
// it the word is a name.
//
// It keeps nothing between two tokens.

#include "tree_sitter/parser.h"

#include <stdbool.h>
#include <string.h>

// In the order of `externals` in grammar.js.
enum Token {
  END,
  EACH_AHEAD,
  SEARCH_AHEAD,
  UNTIL_AHEAD,
  TAKE,
  CONCURRENT,
  PARALLEL,
  PAST_ERROR,
};

// The longest word that the scanner knows, `concurrent`, and its end.
#define WORD 11

static bool is_letter(int32_t c) {
  return (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') || c == '_';
}

static bool is_of_word(int32_t c) { return is_letter(c) || (c >= '0' && c <= '9'); }

// White space that ends no line, and the mark that some editors put at the head of
// a file.
static bool is_blank(int32_t c) { return c == ' ' || c == '\t' || c == '\r' || c == 0xFEFF; }

static void skip(TSLexer *lexer) { lexer->advance(lexer, true); }

static void pass(TSLexer *lexer) { lexer->advance(lexer, false); }

// Goes over what stands between two tokens: white space, the ends of lines among
// it, and comments. The reader goes over the same before the token that it asks for.
static void pass_between(TSLexer *lexer) {
  for (;;) {
    if (is_blank(lexer->lookahead) || lexer->lookahead == '\n') {
      pass(lexer);
    } else if (lexer->lookahead == '#') {
      while (lexer->lookahead != '\n' && !lexer->eof(lexer)) {
        pass(lexer);
      }
    } else {
      return;
    }
  }
}

// Reads the word that begins here. A word longer than any that the scanner knows is
// given as the empty one.
static void read_word(TSLexer *lexer, char word[WORD]) {
  unsigned length = 0;
  while (is_of_word(lexer->lookahead)) {
    if (length < WORD - 1) {
      word[length] = (char)lexer->lookahead;
    }
    length += 1;
    pass(lexer);
  }
  word[length < WORD ? length : 0] = 0;
}

static bool is(const char *word, const char *other) { return strcmp(word, other) == 0; }

// Whether the word that was read is the head of a text and no word: `f"`, `re"` and
// `re'` begin a text with values and a pattern.
static bool begins_text(TSLexer *lexer, const char *word) {
  return (is(word, "f") && lexer->lookahead == '"') ||
         (is(word, "re") && (lexer->lookahead == '"' || lexer->lookahead == '\''));
}

// Whether a name and `in` follow here.
static bool name_and_in_follow(TSLexer *lexer) {
  char word[WORD];
  pass_between(lexer);
  if (!is_letter(lexer->lookahead)) {
    return false;
  }
  read_word(lexer, word);
  if (begins_text(lexer, word)) {
    return false;
  }
  pass_between(lexer);
  if (!is_letter(lexer->lookahead)) {
    return false;
  }
  read_word(lexer, word);
  return is(word, "in");
}

// Whether a mark and one more character follow here.
static bool two(TSLexer *lexer, int32_t second) {
  pass(lexer);
  return lexer->lookahead == second;
}

// Whether the line that begins here goes on with the line above it. `each` is set
// where the line begins with the `each` of a call.
static bool goes_on(TSLexer *lexer, const bool *valid, bool *each) {
  switch (lexer->lookahead) {
    // An end of its own, which the grammar takes.
    case ';':
    case '<':
    case '>':
      return true;
    // `+=` and the like give a name a value, and need none before them.
    case '+':
    case '*':
    case '/':
    case '%':
      return !two(lexer, '=');
    case '?':
      return two(lexer, '?');
    case '=':
      return two(lexer, '=');
    case '!':
      return two(lexer, '=');
    case '&':
      return two(lexer, '&');
    case '|':
      return two(lexer, '|');
    default:
      break;
  }
  if (!is_letter(lexer->lookahead)) {
    return false;
  }
  char word[WORD];
  read_word(lexer, word);
  if (begins_text(lexer, word)) {
    return false;
  }
  // The words that need a value before them, and the parts of a step that stand
  // after its value and are never names.
  static const char *const after[] = {
    "and", "or", "in", "starts", "ends", "matches", "else", "retry", "as", "where",
  };
  for (unsigned i = 0; i < sizeof(after) / sizeof(after[0]); i++) {
    if (is(word, after[i])) {
      return true;
    }
  }
  // These three may be the names of actions: they go on only where the grammar can
  // take them, after the list of an `each`.
  if (is(word, "take")) {
    return valid[TAKE];
  }
  if (is(word, "concurrent")) {
    return valid[CONCURRENT];
  }
  if (is(word, "parallel")) {
    return valid[PARALLEL];
  }
  // An argument with its name: a name and `=` on the line of the name, with or
  // without space between them.
  while (is_blank(lexer->lookahead)) {
    pass(lexer);
  }
  if (lexer->lookahead == '=') {
    pass(lexer);
    return lexer->lookahead != '=' && lexer->lookahead != '>';
  }
  if (is(word, "each")) {
    pass_between(lexer);
    if (!is_letter(lexer->lookahead)) {
      return false;
    }
    read_word(lexer, word);
    if (begins_text(lexer, word)) {
      return false;
    }
    pass_between(lexer);
    if (is_letter(lexer->lookahead)) {
      read_word(lexer, word);
      *each = is(word, "in");
    }
    return *each;
  }
  return false;
}

void *tree_sitter_cotl_external_scanner_create(void) { return NULL; }

void tree_sitter_cotl_external_scanner_destroy(void *payload) { (void)payload; }

unsigned tree_sitter_cotl_external_scanner_serialize(void *payload, char *buffer) {
  (void)payload;
  (void)buffer;
  return 0;
}

void tree_sitter_cotl_external_scanner_deserialize(void *payload, const char *buffer,
                                                   unsigned length) {
  (void)payload;
  (void)buffer;
  (void)length;
}

bool tree_sitter_cotl_external_scanner_scan(void *payload, TSLexer *lexer, const bool *valid) {
  (void)payload;
  while (is_blank(lexer->lookahead)) {
    skip(lexer);
  }

  if (lexer->lookahead == '\n' && valid[END]) {
    // The token stands before what the next line holds, after the empty lines
    // between them. A comment is a token of its own, so where one comes first the
    // token stands before it.
    bool comment = false;
    for (;;) {
      if (is_blank(lexer->lookahead) || lexer->lookahead == '\n') {
        skip(lexer);
        if (!comment) {
          lexer->mark_end(lexer);
        }
      } else if (lexer->lookahead == '#') {
        comment = true;
        while (lexer->lookahead != '\n' && !lexer->eof(lexer)) {
          skip(lexer);
        }
      } else {
        break;
      }
    }
    bool each = false;
    if (!goes_on(lexer, valid, &each)) {
      lexer->result_symbol = END;
      return true;
    }
    // After a comment the scanner is asked again, and says it then.
    if (each && valid[EACH_AHEAD] && !comment) {
      lexer->result_symbol = EACH_AHEAD;
      return true;
    }
    return false;
  }

  // Where no end can be taken, the end of a line is white space.
  while (is_blank(lexer->lookahead) || lexer->lookahead == '\n') {
    skip(lexer);
  }
  if (!is_letter(lexer->lookahead)) {
    return false;
  }
  lexer->mark_end(lexer);
  char word[WORD];
  read_word(lexer, word);
  if (begins_text(lexer, word)) {
    return false;
  }
  if (valid[SEARCH_AHEAD] &&
      (is(word, "any") || is(word, "all") || is(word, "count") || is(word, "first"))) {
    if (name_and_in_follow(lexer)) {
      lexer->result_symbol = SEARCH_AHEAD;
      return true;
    }
    return false;
  }
  if (valid[EACH_AHEAD] && is(word, "each")) {
    if (name_and_in_follow(lexer)) {
      lexer->result_symbol = EACH_AHEAD;
      return true;
    }
    return false;
  }
  if (valid[UNTIL_AHEAD] && is(word, "until")) {
    while (is_blank(lexer->lookahead)) {
      pass(lexer);
    }
    if (lexer->lookahead != '\n' && lexer->lookahead != '#' && !lexer->eof(lexer)) {
      lexer->result_symbol = UNTIL_AHEAD;
      return true;
    }
  }
  return false;
}
