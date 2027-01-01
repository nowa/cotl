// The scanner of the grammar of cotl: what the grammar cannot tell by the token
// that comes next (RFC 0017, "The language: its text", under "Lines" and "Words
// that are read by their place").
//
// It gives tokens of no length, and one mark, the dot of a name:
//
// - `_end`, where the end of a line ends an item, a step or a `let` at the head of a
//   value: where the grammar can take an end and the next line that holds something
//   does not go on with the line above;
// - `_end_of_part`, the same behind a part of a `match`, where an `else` on the next line
//   is the next part;
// - `_each_ahead` and `_search_ahead`, before `each`, and before `any`, `all`,
//   `count` and `first`, where a name and `in` follow the word;
// - `_until_ahead`, before `until`, where something follows the word on its line;
// - `_match_ahead`, before `match`, where a value and a `{` follow the word;
// - `_fails_ahead`, before `fails`, where a text or a record follows the word;
// - `_dot`, `_dot_of_line` and `_dot_joined`, a dot with a word after it. Outside
//   brackets the word and what stands before the dot are on the line of the dot. The
//   last of the three has nothing between it and what stands before it.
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
  END_OF_PART,
  EACH_AHEAD,
  SEARCH_AHEAD,
  UNTIL_AHEAD,
  MATCH_AHEAD,
  FAILS_AHEAD,
  DOT,
  DOT_OF_LINE,
  DOT_JOINED,
  TAKE,
  CONCURRENT,
  PARALLEL,
  KEEPS,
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

// Goes over a character that stands before the token: the token begins after it.
static void skip(TSLexer *lexer) { lexer->advance(lexer, true); }

// Goes over a character to look at what comes after it. Where the token begins is
// left as it is, and where it ends is where the scanner marked it.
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

// Whether the word that was read is the head of a text and no word: `f"`, `x"`, `re"`
// and `re'` begin a text with values, bytes and a pattern.
static bool begins_text(TSLexer *lexer, const char *word) {
  return ((is(word, "f") || is(word, "x")) && lexer->lookahead == '"') ||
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

// The words that stand between two values.
static bool is_between(const char *word) {
  return is(word, "and") || is(word, "or") || is(word, "not") || is(word, "in") ||
         is(word, "starts") || is(word, "ends") || is(word, "matches");
}

// The words that are never names, and with which no value begins that is a name or a
// written one.
static bool ends_value(const char *word) {
  return is(word, "if") || is(word, "then") || is(word, "else") || is(word, "for") ||
         is(word, "where") || is(word, "let") || is(word, "as") || is(word, "when") ||
         is(word, "gives") || is(word, "retry");
}

// Goes over a text in quotes, from its first quote. A quote inside the braces of a text
// with values ends it here: such a text is seldom what a `match` is asked of.
static void pass_text(TSLexer *lexer) {
  int32_t quote = lexer->lookahead;
  pass(lexer);
  while (lexer->lookahead != quote && !lexer->eof(lexer)) {
    if (quote == '"' && lexer->lookahead == '\\') {
      pass(lexer);
    }
    pass(lexer);
  }
  pass(lexer);
}

// Whether the brackets that open here hold the parts of a `match`: a `=>` that stands in no
// brackets inside them. A record has none, and neither have the steps of a block.
static bool has_arrow(TSLexer *lexer) {
  unsigned open = 0;
  while (!lexer->eof(lexer)) {
    int32_t c = lexer->lookahead;
    if (c == '#') {
      pass_between(lexer);
    } else if (c == '"' || c == '\'') {
      pass_text(lexer);
    } else if (c == '(' || c == '[' || c == '{') {
      open += 1;
      pass(lexer);
    } else if (c == ')' || c == ']' || c == '}') {
      open -= 1;
      if (open == 0) {
        return false;
      }
      pass(lexer);
    } else if (c == '=' && open == 1) {
      if (two(lexer, '>')) {
        return true;
      }
    } else {
      pass(lexer);
    }
  }
  return false;
}

// The words of an `example` that have a record behind them: `example match keeps {n: 1}`.
static bool is_of_example(const char *word) {
  return is(word, "given") || is(word, "fails") || is(word, "keeps");
}

// Whether the brackets that open here hold a record, which begins with a field or is empty.
// The parts of a `match` begin with what they fit.
static bool holds_record(TSLexer *lexer) {
  pass(lexer);
  pass_between(lexer);
  int32_t c = lexer->lookahead;
  if (c == '}' || c == '(') {
    return true;
  }
  if (c == '"' || c == '\'') {
    pass_text(lexer);
  } else if (is_letter(c)) {
    char word[WORD];
    read_word(lexer, word);
  } else {
    return false;
  }
  pass_between(lexer);
  return lexer->lookahead == ':';
}

// Whether the value of a `match` follows here, which begins with a name or a written
// value, and a `{` behind it. No other text has two values beside one another and a
// brace after them, so without that the word is a name.
//
// Inside brackets the value may begin on a line below, and nothing here says whether the
// word stands in some. Outside them `match` may be an action, and the line below it one
// more step with a `{` in it. So there the brackets have to hold parts.
static bool value_and_brace_follow(TSLexer *lexer) {
  while (is_blank(lexer->lookahead)) {
    pass(lexer);
  }
  int32_t first = lexer->lookahead;
  bool below = first == '\n' || first == '#';
  if (below) {
    pass_between(lexer);
    first = lexer->lookahead;
  }
  if (!is_of_word(first) && first != '"' && first != '\'') {
    return false;
  }
  unsigned open = 0;
  bool begun = false;
  bool complete = false;
  // Whether the value so far is a word of an `example`, and nothing beside it.
  bool of_example = false;
  for (;;) {
    int32_t c = lexer->lookahead;
    if (lexer->eof(lexer)) {
      return false;
    }
    if (is_blank(c)) {
      pass(lexer);
    } else if (c == '\n' || c == '#') {
      pass_between(lexer);
    } else if (is_of_word(c)) {
      char word[WORD];
      read_word(lexer, word);
      if (begins_text(lexer, word)) {
        pass_text(lexer);
      } else if (open == 0 && (ends_value(word) || (!begun && is_between(word)))) {
        return false;
      } else if (is_between(word)) {
        complete = false;
        continue;
      }
      if (open == 0 && complete) {
        return false;
      }
      of_example = !begun && is_of_example(word);
      begun = true;
      complete = true;
    } else if (c == '"' || c == '\'') {
      pass_text(lexer);
      if (open == 0 && complete) {
        return false;
      }
      of_example = false;
      begun = true;
      complete = true;
    } else if (c == '{' && open == 0 && complete) {
      if (below) {
        return has_arrow(lexer);
      }
      return !(of_example && holds_record(lexer));
    } else if (c == '(' || c == '[' || c == '{') {
      of_example = false;
      open += 1;
      pass(lexer);
    } else if (c == ')' || c == ']' || c == '}') {
      if (open == 0) {
        return false;
      }
      open -= 1;
      complete = true;
      pass(lexer);
    } else if (open == 0 && (c == ',' || c == ';' || c == ':')) {
      return false;
    } else if (open == 0 && c == '=') {
      // `=` and `=>` end a value, and `==` stands in one.
      if (!two(lexer, '=')) {
        return false;
      }
      pass(lexer);
      complete = false;
    } else {
      complete = false;
      pass(lexer);
    }
  }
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
    // One more of the records that a declaration names, or `||`, which is of another
    // language.
    case '|':
      return true;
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
      // Behind a part of a `match` an `else` is the next part.
      return valid[END] || !is(word, "else");
    }
  }
  // These four may be the names of actions: they go on only where the grammar can
  // take them, after the list of an `each`, and `keeps` after what an example gives.
  // Past an error tree-sitter says of every
  // token that it can be taken, so there they go on, whatever is above them.
  if (is(word, "take")) {
    return valid[TAKE];
  }
  if (is(word, "concurrent")) {
    return valid[CONCURRENT];
  }
  if (is(word, "parallel")) {
    return valid[PARALLEL];
  }
  if (is(word, "keeps")) {
    return valid[KEEPS];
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

// Goes over the dot that stands here, where it is one of a name: where `in_line` is
// set, a word follows it on its line.
static bool dot(TSLexer *lexer, bool in_line) {
  pass(lexer);
  lexer->mark_end(lexer);
  while (in_line && is_blank(lexer->lookahead)) {
    pass(lexer);
  }
  return !in_line || is_letter(lexer->lookahead);
}

// Takes a dot of a name that is not joined to what stands before it. `over` is set
// where the end of a line stands between the two.
static bool dot_after(TSLexer *lexer, const bool *valid, bool over) {
  // A value ends at the end of a line only outside brackets. Before the block of an
  // `if`, and wherever else a word or a mark has to follow the value, the line cannot
  // end either, so there the scanner takes a dot as it does inside brackets. To be told
  // of those marks as well would make the parser half as large again.
  bool in_line = valid[DOT_OF_LINE] || valid[END] || valid[END_OF_PART];
  if ((in_line && over) || !dot(lexer, in_line)) {
    return false;
  }
  lexer->result_symbol = valid[DOT] ? DOT : DOT_OF_LINE;
  return true;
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
  // Past an error every token can be taken, and a dot is then one of the other two.
  if (valid[DOT_JOINED] && !valid[DOT] && !valid[DOT_OF_LINE] && lexer->lookahead == '.') {
    lexer->result_symbol = DOT_JOINED;
    return dot(lexer, true);
  }
  while (is_blank(lexer->lookahead)) {
    skip(lexer);
  }

  if (lexer->lookahead == '\n' && (valid[END] || valid[END_OF_PART])) {
    // The token stands before what the next line holds, after the empty lines
    // between them. A comment is a token of its own, so where one comes first the
    // token stands before it: from there on the scanner only looks ahead.
    bool comment = false;
    for (;;) {
      if (is_blank(lexer->lookahead) || lexer->lookahead == '\n') {
        if (comment) {
          pass(lexer);
        } else {
          skip(lexer);
          lexer->mark_end(lexer);
        }
      } else if (lexer->lookahead == '#') {
        comment = true;
        while (lexer->lookahead != '\n' && !lexer->eof(lexer)) {
          pass(lexer);
        }
      } else {
        break;
      }
    }
    bool each = false;
    if (!goes_on(lexer, valid, &each)) {
      lexer->result_symbol = valid[END] ? END : END_OF_PART;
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
  bool over = false;
  while (is_blank(lexer->lookahead) || lexer->lookahead == '\n') {
    over = over || lexer->lookahead == '\n';
    skip(lexer);
  }
  if (lexer->lookahead == '.' && (valid[DOT] || valid[DOT_OF_LINE])) {
    return dot_after(lexer, valid, over);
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
  if (valid[MATCH_AHEAD] && is(word, "match")) {
    if (value_and_brace_follow(lexer)) {
      lexer->result_symbol = MATCH_AHEAD;
      return true;
    }
    return false;
  }
  if (valid[FAILS_AHEAD] && is(word, "fails")) {
    pass_between(lexer);
    if (is_letter(lexer->lookahead)) {
      read_word(lexer, word);
      if (!is(word, "f")) {
        return false;
      }
    } else if (lexer->lookahead == '{') {
      lexer->result_symbol = FAILS_AHEAD;
      return true;
    }
    if (lexer->lookahead == '"' || lexer->lookahead == '\'') {
      lexer->result_symbol = FAILS_AHEAD;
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
