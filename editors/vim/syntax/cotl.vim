" Vim syntax file
" Language: cotl
"
" The colours of cotl for Vim, and for Neovim where no parser is set up. It reads
" what the grammar in the form of TextMate reads: comments, texts, patterns and
" numbers, the words that are never names, and a word that is read by its place
" where its line shows that. `editors/check.py` holds it to the reader of the
" language.
"
" Where two rules begin at the same byte, Vim takes the one that is written later:
" the rules stand here from the one that gives way to the one that holds.
"
" In the patterns:
"   %([A-Za-z0-9_.])@1<!                no name and no dot stands before
"   %([A-Za-z0-9_])@!                   the word ends here
"   %([ \t]*:)@!                        it is no key of a record
"   %([ \t]*%(\=%([=>])@!|\+\=|:))@!    and nothing is given to it
"   %(^%ufeff?[ \t]*)@<=                it begins its line

if exists('b:current_syntax')
  finish
endif

let s:cpo = &cpo
set cpo&vim

syn case match
syn sync fromstart

" Marks of operations, and a name before a round bracket.
syn match cotlOperator /==\|!=\|<=\|>=\|??\|=>\|+=\|[-+*\/%<>=|]/
syn match cotlFunction /\v%([A-Za-z0-9_.])@1<![A-Za-z_][A-Za-z0-9_]*%(\.[A-Za-z_][A-Za-z0-9_]*)*\(@=/

" Words that are words wherever they stand.
syn match cotlOperatorWord /\v%([A-Za-z0-9_.])@1<!%(any|all|count|first)%([A-Za-z0-9_])@!%([ \t]+[A-Za-z_][A-Za-z0-9_]*[ \t]+in%([A-Za-z0-9_])@!)@=/
syn match cotlKeyword /\v%([A-Za-z0-9_.])@1<!%(let|as|when|gives)%([A-Za-z0-9_])@!%([ \t]*:)@!/
syn match cotlControl /\v%([A-Za-z0-9_.])@1<!%(if|then|else|for|where|retry)%([A-Za-z0-9_])@!%([ \t]*:)@!/
syn match cotlOperatorWord /\v%([A-Za-z0-9_.])@1<!%(and|or|not|in|starts|ends|matches)%([A-Za-z0-9_])@!%([ \t]*:)@!/
syn match cotlConstant /\v%([A-Za-z0-9_.])@1<!%(true|false|none)%([A-Za-z0-9_])@!%([ \t]*:)@!/

syn match cotlNumber /\v%([A-Za-z0-9_])@1<!%(0x\x+%(_\x+)*|0o\o+%(_\o+)*|0b[01]+%(_[01]+)*|[0-9]+%(_[0-9]+)*%(\.[0-9]+%(_[0-9]+)*)?%(ms|s|m|h|d)?)%([A-Za-z0-9_])@!/

" The word after a dot is a name whatever it is, also where white space stands
" between the two. It is taken with its dot, so that no rule of a word finds it.
syn match cotlDotted /\.[ \t]\+[A-Za-z_][A-Za-z0-9_]*/

" Texts, with the values that stand in one, patterns and bytes.
syn match cotlEscapeWrong /\\./ contained
syn match cotlEscape /\\\%(["\\nrt]\|u{[0-9a-fA-F]\{1,6}}\)/ contained
syn region cotlText start=/'/ end=/'/
syn region cotlText start=/"/ skip=/\\./ end=/"/ contains=cotlEscapeWrong,cotlEscape
" A text block. Of two regions that begin at one place the last one written is taken.
syn match cotlLineGoesOn /\\$/ contained
syn region cotlText start=/'''/ end=/'''/
syn region cotlText start=/"""/ skip=/\\./ end=/"""/ contains=cotlEscapeWrong,cotlEscape,cotlLineGoesOn
syn region cotlBraces matchgroup=cotlBracket start=/{/ end=/}/ contained transparent contains=cotlBraces,@cotlValues
syn region cotlRound matchgroup=cotlBracket start=/(/ end=/)/ contained transparent contains=cotlBraces,cotlRound,@cotlValues
syn region cotlValueInText matchgroup=cotlValueMark start=/{/ end=/}/ contained contains=cotlBraces,@cotlValues
syn match cotlBraceEscape /{{\|}}/ contained
syn region cotlTextWithValues start=/\v%([A-Za-z0-9_])@1<!f"/ skip=/\\./ end=/"/ contains=cotlValueInText,cotlBraceEscape,cotlEscapeWrong,cotlEscape
syn region cotlTextWithValues start=/\v%([A-Za-z0-9_])@1<!f'/ end=/'/ contains=cotlValueInText,cotlBraceEscape
syn region cotlTextWithValues start=/\v%([A-Za-z0-9_])@1<!f"""/ skip=/\\./ end=/"""/ contains=cotlValueInText,cotlBraceEscape,cotlEscapeWrong,cotlEscape,cotlLineGoesOn
syn region cotlTextWithValues start=/\v%([A-Za-z0-9_])@1<!f'''/ end=/'''/ contains=cotlValueInText,cotlBraceEscape
syn region cotlPattern start=/\v%([A-Za-z0-9_])@1<!re'/ skip=/\\./ end=/'/ excludenl end=/$/
syn region cotlPattern start=/\v%([A-Za-z0-9_])@1<!re"/ skip=/\\./ end=/"/ excludenl end=/$/
syn region cotlBytes start=/\v%([A-Za-z0-9_])@1<!x"/ end=/"/

" A comment ends before the end of its line, of which a carriage return is a part
" where Vim reads the file with the ends of lines of another system.
syn match cotlComment /#[^\r]*/ contains=@Spell

syn cluster cotlValues contains=cotlMatch,cotlFails,cotlMatchParts,cotlTake,cotlOperator,cotlFunction,cotlOperatorWord,cotlKeyword,cotlControl,cotlConstant,cotlNumber,cotlDotted,cotlText,cotlTextWithValues,cotlPattern,cotlBytes,cotlComment

" Words that are read by their place in a step.
" `given`, `fails` and `keeps` are words of an example from `example` at the beginning
" of a line to the end of the line, before a value: on no other line are they. After each
" stands none of the words that are never names and begin no value, no `not in`, no
" `take` with a value, and no name with `=`; a minus takes away from a name. One that
" stands before another of them is a name, and so is one behind `match` whose brackets
" hold parts.
syn match cotlGiven /\v%([A-Za-z0-9_.])@1<!%(%([^A-Za-z0-9_.]match[ \t]+)@<=%(given|fails|keeps)[ \t]*\{%([ \t]*%([}(]|%([A-Za-z_][A-Za-z0-9_]*|"%(\\.|[^"\\])*"|'[^']*')[ \t]*:))@!)@!%(given|fails|keeps)%([A-Za-z0-9_])@!%([ \t]+%(and|or|in|then|else|for|where|let|as|when|gives|starts|ends|matches|retry)%([A-Za-z0-9_])@!)@!%([ \t]+not[ \t]+in%([A-Za-z0-9_])@!)@!%([ \t]+take%([A-Za-z0-9_])@!%([ \t]+%(and|or|in|then|else|for|where|let|as|when|gives|starts|ends|matches|retry)%([A-Za-z0-9_])@!)@!%([ \t]*[{"']|[ \t]+[A-Za-z0-9_([])@=)@!%([ \t]+[A-Za-z_][A-Za-z0-9_]*[ \t]*\=%([=>])@!)@!%([ \t]*[{"']|[ \t]+[A-Za-z0-9_([])@=%([ \t]+%(given|fails|keeps)%([A-Za-z0-9_])@!%([ \t]+%(and|or|in|then|else|for|where|let|as|when|gives|starts|ends|matches|retry)%([A-Za-z0-9_])@!)@!%([ \t]+not[ \t]+in%([A-Za-z0-9_])@!)@!%([ \t]+take%([A-Za-z0-9_])@!%([ \t]+%(and|or|in|then|else|for|where|let|as|when|gives|starts|ends|matches|retry)%([A-Za-z0-9_])@!)@!%([ \t]*[{"']|[ \t]+[A-Za-z0-9_([])@=)@!%([ \t]+[A-Za-z_][A-Za-z0-9_]*[ \t]*\=%([=>])@!)@!%([ \t]*[{"']|[ \t]+[A-Za-z0-9_([])@=)@!/ contained
" `fails` in the place of the value of a field, where an example says how a fact or an
" action fails.
syn match cotlFails /\v%(:[ \t]*)@20<=fails%([ \t]*%(f?["']|\{))@=/
syn match cotlModeWord /\v%(single|restart|queue|parallel)%([A-Za-z0-9_])@!/ contained
syn match cotlMode /\v%([A-Za-z0-9_.])@1<!mode%([A-Za-z0-9_])@!%([ \t]+%(single|restart|queue|parallel)%([A-Za-z0-9_])@!)@=/ nextgroup=cotlModeWord skipwhite
syn match cotlTime /\v%([A-Za-z0-9_.])@1<!%(held|every)%([A-Za-z0-9_])@!%([ \t]+[0-9])@=/
syn match cotlEachLine /\v%([A-Za-z0-9_.])@1<!%(concurrent|parallel)%([A-Za-z0-9_])@!%([ \t]*%(\=%([=>])@!|\+\=|:))@!%([ \t]+[A-Za-z_][A-Za-z0-9_]*[ \t]*\=%([=>])@!)@!%([ \t]+[A-Za-z0-9_"'([{-])@=/
syn match cotlTake /\v%([A-Za-z0-9_.])@1<!take%([A-Za-z0-9_])@!%([ \t]*%(\=%([=>])@!|\+\=|:))@!%([ \t]+[A-Za-z_][A-Za-z0-9_]*[ \t]*\=%([=>])@!)@!%([ \t]+[A-Za-z0-9_"'([{-])@=/
syn match cotlEach /\v%([A-Za-z0-9_.])@1<!each%([A-Za-z0-9_])@!%([ \t]+[A-Za-z_][A-Za-z0-9_]*[ \t]+in%([A-Za-z0-9_])@!)@=/
syn region cotlRetry matchgroup=cotlControl start=/\v%([A-Za-z0-9_.])@1<!retry%([A-Za-z0-9_])@!%([ \t]*:)@!/ excludenl end=/$/ transparent contains=@cotlSteps,@cotlValues,cotlRetryWait
syn match cotlPass /\vpass%([A-Za-z0-9_.])@!/ contained
syn match cotlElsePass /\v%([A-Za-z0-9_.])@1<!else%([A-Za-z0-9_])@!%([ \t]+pass%([A-Za-z0-9_.])@!)@=/ nextgroup=cotlPass skipwhite
syn match cotlTo /\vto%([A-Za-z0-9_])@!/ contained
syn match cotlUpTo /\v%([A-Za-z0-9_.])@1<!up%([A-Za-z0-9_])@!%([ \t]+to%([A-Za-z0-9_])@!%([ \t]*%(\=%([=>])@!|\+\=|:))@!)@=/ nextgroup=cotlTo skipwhite
syn match cotlStep /\v%(%(^%ufeff?|[{;])[ \t]*)@<=%(set|while|wait|defer|return|stop|break|continue|fail)%([A-Za-z0-9_.])@!%([ \t]*%(\=%([=>])@!|\+\=|:))@!/
syn match cotlUntil /\vuntil%([A-Za-z0-9_])@!/ contained
syn match cotlWaitUntil /\v%(%(^%ufeff?|[{;])[ \t]*)@<=wait%([ \t]+until%([A-Za-z0-9_])@!%([ \t]*[^ \t\r#])@=)@=/ nextgroup=cotlUntil skipwhite
syn match cotlRetryWait /\v%([A-Za-z0-9_.])@1<!wait%([A-Za-z0-9_])@!%([ \t]*%(\=%([=>])@!|\+\=|:))@!%([ \t]+[A-Za-z_][A-Za-z0-9_]*[ \t]*\=%([=>])@!)@!%([ \t]+[A-Za-z0-9_"'([{-])@=/ contained

syn cluster cotlSteps contains=cotlMode,cotlTime,cotlEachLine,cotlEach,cotlRetry,cotlElsePass,cotlUpTo,cotlStep,cotlWaitUntil

" `match` is a word of the language before a value with a `{` behind it on its line. What
" stands in those brackets is its parts, and each begins with what it fits.
syn match cotlMatch /\v%([A-Za-z0-9_.])@1<!match%([A-Za-z0-9_])@!%([ \t]+%(given|fails|keeps)[ \t]*\{[ \t]*%([}(]|%([A-Za-z_][A-Za-z0-9_]*|"%(\\.|[^"\\])*"|'[^']*')[ \t]*:))@!%([ \t]+%(%(and|or|not|in|then|else|if|for|where|let|as|when|gives|starts|ends|matches|retry)%([A-Za-z0-9_])@!)@![A-Za-z0-9_"']@=%("%(\\.|[^"\\])*"|'[^']*'|\(%([^()]|\([^()]*\))*\)|\=\=|[^;,:={}"'()])*\{)@=/
syn region cotlBlock matchgroup=cotlBracket start=/{/ end=/}/ contained transparent contains=cotlBlock,cotlMatchParts,@cotlSteps,@cotlValues
syn region cotlMatchParts matchgroup=cotlBracket start=/\v%(%([A-Za-z0-9_.])@1<!match[ \t]+%(%(and|or|not|in|then|else|if|for|where|let|as|when|gives|starts|ends|matches|retry)%([A-Za-z0-9_])@!)@![A-Za-z0-9_"']@=%("%(\\.|[^"\\])*"|'[^']*'|\(%([^()]|\([^()]*\))*\)|\=\=|[^;,:={}"'()])*)@<=%(%(match[ \t]+%(given|fails|keeps)[ \t]*)@<=\{[ \t]*%([}(]|%([A-Za-z_][A-Za-z0-9_]*|"%(\\.|[^"\\])*"|'[^']*')[ \t]*:))@!\{/ end=/}/ transparent contains=cotlCase,cotlCasePass,cotlBlock,@cotlValues
syn match cotlCase /\v%(%(^|[{;|])[ \t]*%([A-Za-z_][A-Za-z0-9_]*[ \t]*\.[ \t]*)?)@<=%(%(true|false|none|else)%([A-Za-z0-9_])@!)@![A-Za-z_][A-Za-z0-9_]*%([A-Za-z0-9_])@!%([ \t]*%(\||\=\>|\{|pass%([A-Za-z0-9_.])@!))@=/ contained
syn match cotlCasePass /\v%([A-Za-z0-9_.]|\=\>|\=\>[ \t])@<!pass%([A-Za-z0-9_.])@!%([ \t]*%($|[;}#\r]))@=/ contained

" Words that begin an item of a file.
syn region cotlExample matchgroup=cotlItemWord start=/\v%(^%ufeff?[ \t]*)@<=example%([A-Za-z0-9_.])@!%([ \t]*%(\=%([=>])@!|\+\=|:))@!%([ \t]*[^ \t\r#])@=/ end=/$/ transparent contains=cotlGiven,@cotlSteps,@cotlValues
syn match cotlItemWord /\v%(^%ufeff?[ \t]*)@<=on%([ \t]+[A-Za-z_])@=/
syn match cotlItemWord /\v%(^%ufeff?[ \t]*)@<=keep%([ \t]+[A-Za-z_][A-Za-z0-9_]*[ \t]*\=%([=>])@!)@=/
syn match cotlItemWord /\v%(^%ufeff?[ \t]*)@<=use%([ \t]*["'])@=/
syn match cotlItemWord /\v%(^%ufeff?[ \t]*use[ \t]*%("%(\\.|[^"\\])*"|'[^']*')[ \t]*as[ \t]+[A-Za-z_][A-Za-z0-9_]*[ \t]+)@<=only%([ \t]*\[)@=/
syn match cotlType /\v%(:[ \t[]*)@<=%(text|int|num|duration|time|bytes|bool|list|words|record|any)%([A-Za-z0-9_]|[ \t]*\.)@!/ contained
" Another word there is a record that the file, or one that it uses, declares.
syn match cotlDeclared /\v%(:[ \t[]*)@<=%(%(text|int|num|duration|time|bytes|bool|list|words|record|any)%([A-Za-z0-9_]|[ \t]*\.)@!)@![A-Za-z_][A-Za-z0-9_]*%([A-Za-z0-9_]|[ \t]*\.)@!/ contained
syn match cotlDeclared /\v%(:[ \t[]*[A-Za-z_][A-Za-z0-9_]*[ \t]*\.[ \t]*)@<=[A-Za-z_][A-Za-z0-9_]*%([A-Za-z0-9_]|[ \t]*\.)@!/ contained
" Where white space follows the dot, cotlDotted would take both.
syn match cotlDeclaredDotted /\v%(:[ \t[]*[A-Za-z_][A-Za-z0-9_]*[ \t]*)@<=\.[ \t]+[A-Za-z_][A-Za-z0-9_]*/ contained contains=cotlDeclared
syn region cotlParameters matchgroup=cotlBracket start=/(/ end=/)/ contained transparent contains=cotlType,cotlDeclared,cotlDeclaredDotted,cotlBraces,cotlRound,@cotlValues
syn match cotlItemName /[A-Za-z_][A-Za-z0-9_]*/ contained nextgroup=cotlParameters skipwhite
syn match cotlItemWord /\v%(^%ufeff?[ \t]*)@<=%(fn|action)%([ \t]+[A-Za-z_][A-Za-z0-9_]*[ \t]*\()@=/ nextgroup=cotlItemName skipwhite
syn region cotlFields matchgroup=cotlBracket start=/{/ end=/}/ contained transparent contains=cotlType,cotlDeclared,cotlDeclaredDotted,cotlBraces,cotlRound,@cotlValues
syn match cotlRecordName /[A-Za-z_][A-Za-z0-9_]*/ contained nextgroup=cotlFields skipwhite
syn match cotlItemWord /\v%(^%ufeff?[ \t]*)@<=record%([ \t]+[A-Za-z_][A-Za-z0-9_]*[ \t]*\{)@=/ nextgroup=cotlRecordName skipwhite
syn match cotlOneOf /\v%([A-Za-z_][A-Za-z0-9_]*[ \t]*\.[ \t]*)@<=[A-Za-z_][A-Za-z0-9_]*|[A-Za-z_][A-Za-z0-9_]*%([A-Za-z0-9_]|[ \t]*\.)@!/ contained
syn region cotlSeveral matchgroup=cotlOperator start=/=/ matchgroup=NONE excludenl end=/\v$%(\_s*\|)@!/ contained transparent contains=cotlOneOf,cotlOperator,cotlComment
syn match cotlSeveralName /[A-Za-z_][A-Za-z0-9_]*/ contained nextgroup=cotlSeveral skipwhite
syn match cotlItemWord /\v%(^%ufeff?[ \t]*)@<=record%([ \t]+[A-Za-z_][A-Za-z0-9_]*[ \t]*\=%([=>])@!)@=/ nextgroup=cotlSeveralName skipwhite
" A list that is read as a whole, by the type of its elements.
syn match cotlListType /\v%(\.[ \t]*)@<!%([A-Za-z0-9_])@1<!%(text|int|num|duration|time|bytes|bool|list|words|record|any)%([A-Za-z0-9_]|[ \t]*\.)@!/ contained
syn region cotlElements matchgroup=cotlBracket start=/\[/ end=/\]/ contained transparent contains=cotlElements,cotlOneOf,cotlListType,cotlOperator,cotlComment,cotlText
syn match cotlListIs /=/ contained nextgroup=cotlElements skipwhite
syn match cotlListName /[A-Za-z_][A-Za-z0-9_]*/ contained nextgroup=cotlListIs skipwhite
syn match cotlItemWord /\v%(^%ufeff?[ \t]*)@<=record%([ \t]+[A-Za-z_][A-Za-z0-9_]*[ \t]*\=[ \t]*\[)@=/ nextgroup=cotlListName skipwhite

" The line that says the place.
syn match cotlPlaceWord /\v%([A-Za-z0-9_.])@1<!%(pack|lines)%([A-Za-z0-9_])@!/ contained
syn match cotlPlaceName /\v%(^%ufeff?[ \t]*place[ \t]+)@<=[A-Za-z_][A-Za-z0-9_]*/ contained
syn region cotlPlace matchgroup=cotlItemWord start=/\v%(^%ufeff?[ \t]*)@<=place%([A-Za-z0-9_])@!%([ \t]*%(\=%([=>])@!|\+\=|:))@!/ end=/$/ transparent contains=cotlPlaceWord,cotlPlaceName,cotlComment,cotlText,cotlTextWithValues,cotlPattern

hi def link cotlComment Comment
hi def link cotlText String
hi def link cotlBytes String
hi def link cotlTextWithValues String
hi def link cotlPattern String
hi def link cotlEscape SpecialChar
hi def link cotlBraceEscape SpecialChar
hi def link cotlEscapeWrong Error
hi def link cotlValueMark Special
hi def link cotlNumber Number
hi def link cotlConstant Constant
hi def link cotlOperator Operator
hi def link cotlOperatorWord Operator
hi def link cotlFunction Function
hi def link cotlControl Statement
hi def link cotlStep cotlControl
hi def link cotlWaitUntil cotlControl
hi def link cotlUntil cotlControl
hi def link cotlRetryWait cotlControl
hi def link cotlUpTo cotlControl
hi def link cotlTo cotlControl
hi def link cotlElsePass cotlControl
hi def link cotlPass cotlControl
hi def link cotlEach cotlControl
hi def link cotlMatch cotlControl
hi def link cotlCasePass cotlControl
hi def link cotlEachLine cotlControl
hi def link cotlTake cotlControl
hi def link cotlKeyword Keyword
hi def link cotlGiven cotlKeyword
hi def link cotlFails cotlKeyword
hi def link cotlMode cotlKeyword
hi def link cotlModeWord cotlKeyword
hi def link cotlTime cotlKeyword
hi def link cotlItemWord cotlKeyword
hi def link cotlPlaceWord cotlKeyword
hi def link cotlItemName Function
hi def link cotlPlaceName Identifier
hi def link cotlType Type
hi def link cotlDeclared Type
hi def link cotlRecordName Type
hi def link cotlSeveralName Type
hi def link cotlOneOf Type
hi def link cotlListName Type
hi def link cotlListType Type
hi def link cotlListIs Operator
hi def link cotlCase Type

let b:current_syntax = 'cotl'

let &cpo = s:cpo
unlet s:cpo
