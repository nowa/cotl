/**
 * The grammar of cotl for tree-sitter, after RFC 0017, "The language: its text".
 *
 * Five things of the language are told by more than the token that comes next,
 * and the scanner in src/scanner.c tells them:
 *
 * - where the end of a line ends an item, a step or a `let` at the head of a value;
 * - that `each`, `any`, `all`, `count` and `first` are words of the language before
 *   a name and `in`, and names everywhere else;
 * - that `match` is one before a value with a `{` behind it;
 * - that `until` after `wait` is a word of the language where something follows it
 *   on its line;
 * - that `fails` in the place of the value of a field is one before a text or a record.
 *
 * Every other word of the language that may be a name is one by the place it has
 * in a rule below: tree-sitter gives a word as a word of the language only where
 * the grammar can take it as one.
 */

/// <reference types="tree-sitter-cli/dsl" />
// @ts-check

/** One or more of a rule, with commas between them. */
const listed = rule => seq(rule, repeat(seq(',', rule)));

/**
 * What a bracket holds, with a comma after the last of it where the bracket closes on a
 * later line. The reader refuses that comma on the line of the bracket, and the grammar
 * takes it there too: nothing else can be meant.
 */
const held = rule => optional(seq(listed(rule), optional(',')));

/**
 * The parts of a `match`. The end of a line ends one as it ends a step, also where the next
 * line begins with `else`, which is a part of its own here.
 */
const parts = ($, part) => seq(
  repeat(';'),
  optional(seq(part, repeat(seq($._ends_of_part, part)), optional($._ends_of_part))),
);

module.exports = grammar({
  name: 'cotl',

  externals: $ => [
    $._end,
    $._end_of_part,
    $._each_ahead,
    $._search_ahead,
    $._until_ahead,
    $._match_ahead,
    $._fails_ahead,
    // The dot of a name. The end of a line stands on neither side of it outside
    // brackets, and means nothing inside them: `_dot` is the one of a value, which may
    // stand in brackets, `_dot_of_line` that of a name which never does, and
    // `_dot_joined` the one that stands right after the word that begins a step.
    $._dot,
    $._dot_of_line,
    $._dot_joined,
    // The scanner never gives these four. They stand here so that it is told where
    // the grammar can take them: there, a line that begins with one goes on the
    // step or the example above it, and elsewhere it is a step of its own.
    'take',
    'concurrent',
    'parallel',
    'keeps',
  ],

  extras: $ => [/[ \t\r\n\uFEFF]/, $.comment],

  word: $ => $.word,

  // The three kinds that a query may ask for by one name: what stands in a
  // file, what stands in a block, and a whole value where one is taken.
  supertypes: $ => [$._item, $._step, $._value],

  rules: {
    file: $ => seq(
      repeat(';'),
      optional(seq($._item, repeat(seq($._ends, $._item)), optional($._ends))),
    ),

    _ends: $ => repeat1(choice($._end, ';')),

    _ends_of_part: $ => repeat1(choice($._end_of_part, ';')),

    _item: $ => choice(
      $.place,
      $.use,
      $.let,
      $.function,
      $.declaration,
      $.keep,
      $.action,
      $.rule,
      $.example,
    ),

    place: $ => seq(
      'place',
      field('place', choice($.word, $.text)),
      repeat($.pack),
      optional($.lines),
    ),

    pack: $ => seq('pack', field('file', $.text)),

    lines: $ => seq('lines', field('events', alias($._name_of_line, $.name))),

    use: $ => seq(
      'use',
      field('file', $.text),
      'as',
      field('name', $.word),
      optional($.only),
    ),

    only: $ => seq('only', '[', held($.text), ']'),

    let: $ => seq('let', field('name', $.word), '=', field('value', $._value)),

    keep: $ => seq('keep', field('name', $.word), '=', field('value', $._value)),

    function: $ => seq(
      'fn',
      field('name', $.word),
      $.parameters,
      choice(seq('=', $._body), field('steps', $.block)),
    ),

    action: $ => seq(
      'action',
      field('name', $.word),
      $.parameters,
      field('steps', $.block),
    ),

    // A record that the file declares: with its fields, as one of several records, or as a
    // list that is read as a whole.
    declaration: $ => seq(
      'record',
      field('name', $.word),
      choice(
        seq('{', held($.member), '}'),
        seq('=', $._one_of, repeat1(seq('|', $._one_of))),
        seq('=', field('type', alias($._list_of, $.type))),
      ),
    ),

    _one_of: $ => field('one_of', alias($._name_of_line, $.name)),

    _list_of: $ => seq('[', $.type, ']'),

    member: $ => seq(
      field('name', choice($.word, $.text)),
      ':',
      field('type', $.type),
      optional(seq('=', field('value', $._value))),
    ),

    parameters: $ => seq('(', held($.parameter), ')'),

    parameter: $ => seq(
      field('name', $.word),
      optional(seq(':', field('type', $.type))),
      optional(seq('=', field('value', $._value))),
    ),

    type: $ => choice(
      'text',
      'int',
      'num',
      'duration',
      'time',
      'bytes',
      'bool',
      'list',
      'words',
      'any',
      'record',
      seq($.text, repeat(seq('|', $.text))),
      $._list_of,
      // A record that is declared here or, behind the name of a file, in that one.
      $.name,
    ),

    rule: $ => seq(
      'on',
      listed($.trigger),
      repeat(choice($.held, $.every, $.mode)),
      optional(seq('when', field('when', $._value))),
      choice(field('steps', $.block), seq('=>', field('answer', $._value))),
    ),

    trigger: $ => seq(
      field('event', alias($._name_of_line, $.name)),
      optional(field('asked', choice($.text, $.number, $.duration, $.bytes))),
    ),

    held: $ => seq('held', $.duration),

    every: $ => seq('every', $.duration),

    mode: $ => seq(
      'mode',
      choice(
        'single',
        'restart',
        seq('queue', optional($.number)),
        seq('parallel', optional($.number)),
      ),
    ),

    example: $ => seq(
      'example',
      field('value', $._value),
      optional(seq('given', field('given', $._value))),
      choice(
        seq(
          choice(
            seq('gives', field('gives', $._value)),
            seq('fails', field('fails', $._value)),
          ),
          optional(seq('keeps', field('keeps', $._value))),
        ),
        seq('keeps', field('keeps', $._value)),
      ),
    ),

    // Steps.

    block: $ => seq(
      '{',
      repeat(';'),
      optional(seq($._step, repeat(seq($._ends, $._step)), optional($._ends))),
      '}',
    ),

    _step: $ => choice(
      $.call,
      $.let,
      $.set,
      $.if,
      $.match,
      $.for,
      $.while,
      $.wait,
      $.defer,
      $.return,
      $.stop,
      $.break,
      $.continue,
      $.fail,
    ),

    call: $ => seq(
      field('action', choice(alias($._name_of_line, $.name), alias($._name_after_step_word, $.name))),
      optional(field('value', $._value)),
      repeat($.argument),
      optional($.retry),
      optional($.each),
      optional($.as),
      optional($.else),
    ),

    // A word that begins a step is a name where a dot is joined to it: `wait.all` is the
    // action `all` of what is mounted at `wait`.
    _name_after_step_word: $ => seq(
      alias(
        choice('set', 'while', 'wait', 'defer', 'return', 'stop', 'break', 'continue', 'fail'),
        $.word,
      ),
      alias($._dot_joined, '.'),
      $.word,
      repeat(seq(alias($._dot_of_line, '.'), $.word)),
    ),

    // A name that never stands in brackets: of an event, of events, of an action.
    _name_of_line: $ => prec.right(seq(
      $.word,
      repeat(seq(alias($._dot_of_line, '.'), $.word)),
    )),

    argument: $ => seq(field('name', $.word), '=', field('value', $._value)),

    retry: $ => seq(
      'retry',
      field('times', $._value),
      optional(seq('wait', field('wait', $._value))),
    ),

    each: $ => seq(
      $._each_ahead,
      'each',
      field('name', $.word),
      'in',
      field('list', $._value),
      optional($.where),
      optional($.take),
      optional($.at_once),
    ),

    where: $ => seq('where', $._value),

    take: $ => seq('take', $._value),

    at_once: $ => seq(choice('concurrent', 'parallel'), $._value),

    as: $ => seq('as', field('name', $.word)),

    else: $ => seq('else', choice($.block, 'pass')),

    set: $ => seq(
      'set',
      field('name', $.word),
      repeat(choice(seq(alias($._dot_of_line, '.'), $.word), seq('[', $._value, ']'))),
      choice('=', '+='),
      field('value', $._value),
    ),

    if: $ => seq(
      'if',
      field('test', $._value),
      field('then', $.block),
      optional(seq('else', field('else', choice($.if, $.block)))),
    ),

    match: $ => seq(
      $._match_ahead,
      'match',
      field('value', $._value),
      '{',
      parts($, $.part),
      '}',
    ),

    // The steps of a `match` for what one of these fits.
    part: $ => seq($._cases, field('then', choice($.block, 'pass'))),

    _cases: $ => choice('else', seq($._case, repeat(seq('|', $._case)))),

    _case: $ => field('case', choice(
      alias($._name_of_line, $.name),
      $.text,
      $.number,
      $.duration,
      alias($._number_below_zero, $.negative),
      $.bytes,
      $.true,
      $.false,
      $.none,
    )),

    _number_below_zero: $ => seq('-', choice($.number, $.duration)),

    for: $ => seq(
      'for',
      field('name', $.word),
      'in',
      field('list', $._value),
      optional($.where),
      optional($.take),
      field('steps', $.block),
    ),

    while: $ => seq('while', field('test', $._value), field('steps', $.block)),

    wait: $ => seq(
      'wait',
      choice(
        field('for', $._value),
        seq(
          $._until_ahead,
          'until',
          field('until', $._value),
          'up',
          'to',
          field('limit', $._value),
          optional($.else),
        ),
      ),
    ),

    defer: $ => seq('defer', field('steps', $.block)),

    return: $ => seq('return', $._value),

    stop: _ => 'stop',

    break: _ => 'break',

    continue: _ => 'continue',

    fail: $ => seq('fail', $._value),

    // Values. Each kind of value stands below the kinds that hold it, in the order
    // of the RFC, and that order says how the operators bind. The one number that
    // the rules carry says another thing: where a value could end or go on, as the
    // list and the `where` of a search can, it goes on. The two sides of an
    // operation are its `left` and its `right`. What an index or a field is taken
    // of is its `base`, and what stands in the brackets of an index its `key`.

    _body: $ => seq(repeat(seq($.let, choice($._end, ';'))), field('value', $._value)),

    _value: $ => choice($.conditional, $.match_value, $._or),

    conditional: $ => seq(
      'if',
      field('test', $._value),
      'then',
      field('then', $._value),
      'else',
      field('else', $._value),
    ),

    // A `match` that is a value, whose parts have a value each.
    match_value: $ => seq(
      $._match_ahead,
      'match',
      field('value', $._value),
      '{',
      parts($, $.value_part),
      '}',
    ),

    value_part: $ => seq($._cases, '=>', field('then', $._value)),

    _or: $ => choice($.or, $._and),

    or: $ => prec.left(1, seq(field('left', $._or), 'or', field('right', $._and))),

    _and: $ => choice($.and, $._not),

    and: $ => prec.left(1, seq(field('left', $._and), 'and', field('right', $._not))),

    _not: $ => choice($.not, $._test),

    not: $ => seq('not', $._not),

    _test: $ => choice($.test, $._default),

    test: $ => prec.left(1, seq(
      field('left', $._default),
      field('compare', choice(
        '==',
        '!=',
        '<',
        '<=',
        '>',
        '>=',
        'in',
        seq('not', 'in'),
        'starts',
        'ends',
        'matches',
      )),
      field('right', $._default),
    )),

    _default: $ => choice($.default, $._sum),

    default: $ => prec.left(1, seq(field('left', $._default), '??', field('right', $._sum))),

    _sum: $ => choice($.sum, $._product),

    sum: $ => prec.left(1, seq(
      field('left', $._sum),
      choice('+', '-'),
      field('right', $._product),
    )),

    _product: $ => choice($.product, $._unary),

    product: $ => prec.left(1, seq(
      field('left', $._product),
      choice('*', '/', '%'),
      field('right', $._unary),
    )),

    _unary: $ => choice($.negative, $._piece),

    negative: $ => seq('-', $._piece),

    _piece: $ => choice($.name, $._piece_but_name),

    // A dot after a name goes on the name, so the piece before the dot of a field
    // is never a name alone.
    _piece_but_name: $ => choice($.field_access, $.index, $._atom_but_name),

    field_access: $ => prec.left(1, seq(
      field('base', $._piece_but_name),
      alias($._dot, '.'),
      field('field', $.word),
    )),

    index: $ => prec.left(1, seq(field('base', $._piece), '[', field('key', $._value), ']')),

    _atom_but_name: $ => choice(
      $.function_call,
      $.text,
      $.text_with_values,
      $.pattern,
      $.bytes,
      $.number,
      $.duration,
      $.true,
      $.false,
      $.none,
      $.list,
      $.built_list,
      $.record,
      $.built_record,
      $.search,
      $.round,
    ),

    // A function that is used: its name, and what it is given in round brackets.
    function_call: $ => prec(1, seq(
      field('function', $.name),
      '(',
      held(choice($._value, $.function_given, alias($._named, $.argument))),
      ')',
    )),

    _named: $ => seq(
      field('name', $.word),
      '=',
      field('value', choice($._value, $.function_given)),
    ),

    function_given: $ => seq(field('name', $.word), '=>', field('value', $._value)),

    true: _ => 'true',

    false: _ => 'false',

    none: _ => 'none',

    list: $ => seq('[', held($._value), ']'),

    built_list: $ => seq(
      '[',
      field('value', $._value),
      'for',
      field('name', $.word),
      'in',
      field('list', $._value),
      optional($.where),
      optional($.take),
      ']',
    ),

    record: $ => seq('{', held($.field), '}'),

    built_record: $ => seq(
      '{',
      field('key', seq('(', $._value, ')')),
      ':',
      field('value', $._value),
      'for',
      field('name', $.word),
      'in',
      field('list', $._value),
      optional($.where),
      optional($.take),
      '}',
    ),

    field: $ => seq(
      // A call stands there in what an example is given: the calls that the value is for.
      field('key', choice($.word, $.text, $.function_call, seq('(', $._value, ')'))),
      ':',
      field('value', choice($._value, $.given_failure)),
    ),

    // The failure of a fact or of an action in what an example is given.
    given_failure: $ => seq($._fails_ahead, 'fails', field('failure', $._value)),

    // What follows a search goes on the search: its list takes the operators that a
    // list may hold, and its `where` the whole value after it.
    search: $ => prec.right(seq(
      $._search_ahead,
      field('what', choice('any', 'all', 'count', 'first')),
      field('name', $.word),
      'in',
      field('list', $._default),
      optional($.where),
    )),

    round: $ => seq('(', $._body, ')'),

    // A dot after a name goes on the name.
    name: $ => prec.right(seq($.word, repeat(seq(alias($._dot, '.'), $.word)))),

    word: _ => /[A-Za-z_][A-Za-z0-9_]*/,

    number: _ => token(choice(
      /[0-9]+(_[0-9]+)*(\.[0-9]+(_[0-9]+)*)?/,
      /0x[0-9A-Fa-f]+(_[0-9A-Fa-f]+)*/,
      /0o[0-7]+(_[0-7]+)*/,
      /0b[01]+(_[01]+)*/,
    )),

    duration: _ => /[0-9]+(_[0-9]+)*(\.[0-9]+(_[0-9]+)*)?(ms|s|m|h|d)/,

    // Texts. What is inside one is a token directly after the token before it, and
    // stands before a comment and before white space, which a text holds as they are.

    text: $ => choice(
      seq('"', repeat(choice($._text_piece, $.escape)), '"'),
      seq('\'', optional($._text_as_it_is), '\''),
      // Three quotes end a text block wherever they stand, and fewer are its own. That the
      // last ones stand on a line of their own is told by the reader of the tool, and not
      // here, as is where a value in braces ends.
      seq('"""', repeat(choice($._text_piece, $._quotes, $._escape_in_block)), '"""'),
      seq('\'\'\'', repeat(choice($._text_as_it_is, $._single_quotes)), '\'\'\''),
    ),

    _quotes: _ => token.immediate(/""?/),

    _single_quotes: _ => token.immediate(/''?/),

    // A backslash at the end of a line takes the line end away.
    _escape_in_block: $ => choice($.escape, alias($._line_goes_on, $.escape)),

    _line_goes_on: _ => token.immediate(/\\\r?\n/),

    _text_piece: _ => token.immediate(prec(1, /[^"\\]+/)),

    _text_as_it_is: _ => token.immediate(prec(1, /[^']+/)),

    escape: _ => token.immediate(/\\(["\\nrt]|u\{[0-9a-fA-F]{1,6}\})/),

    text_with_values: $ => choice(
      seq('f"', repeat(choice($._text_with_values_piece, $.escape, $._of_braces)), '"'),
      seq('f\'', repeat(choice($._as_it_is_with_values, $._of_braces)), '\''),
      seq(
        'f"""',
        repeat(choice($._text_with_values_piece, $._quotes, $._escape_in_block, $._of_braces)),
        '"""',
      ),
      seq(
        'f\'\'\'',
        repeat(choice($._as_it_is_with_values, $._single_quotes, $._of_braces)),
        '\'\'\'',
      ),
    ),

    _of_braces: $ => choice(
      alias(choice(token.immediate('{{'), token.immediate('}}')), $.escape),
      $.value_in_text,
    ),

    _text_with_values_piece: _ => token.immediate(prec(1, /[^"\\{}]+/)),

    _as_it_is_with_values: _ => token.immediate(prec(1, /[^'{}]+/)),

    value_in_text: $ => seq(token.immediate('{'), $._value, '}'),

    pattern: $ => choice(
      seq('re"', optional(alias($._pattern_in_double, $.pattern_text)), '"'),
      seq('re\'', optional(alias($._pattern_in_single, $.pattern_text)), '\''),
    ),

    _pattern_in_double: _ => token.immediate(prec(1, /([^"\\\n]|\\[^\n])+/)),

    _pattern_in_single: _ => token.immediate(prec(1, /([^'\\\n]|\\[^\n])+/)),

    // Two hexadecimal digits for each byte, with white space between two bytes. Digits
    // that are no pair are not told here: the reader of the tool does that.
    bytes: $ => seq('x"', optional($._bytes_inside), '"'),

    _bytes_inside: _ => token.immediate(prec(1, /[0-9A-Fa-f \t\r\n]+/)),

    // A comment ends before the end of its line, of which a carriage return is a part.
    comment: _ => token(/#[^\n\r]*/),
  },
});
