;;; cotl-ts-mode.el --- Major mode for cotl, on tree-sitter  -*- lexical-binding: t; -*-

;; Version: 0.1.0
;; Package-Requires: ((emacs "29.1"))
;; Keywords: languages
;; SPDX-License-Identifier: MIT OR Apache-2.0

;;; Commentary:

;; A major mode for files of cotl.  The colours come from the tree of the
;; grammar for tree-sitter, `tree-sitter-cotl' beside this folder, which is
;; compiled into a folder where Emacs looks for parsers, under the name
;; `libtree-sitter-cotl'.  What `cotl check' finds while a file is written
;; comes from `cotl lsp', through Eglot: the mode tells Eglot how the server
;; is started, and `M-x eglot' starts it.
;;
;; The patterns of the highlighting are not written here: they are made
;; from `tree-sitter-cotl/queries/highlights.scm' by `queries.cotl', with
;; the faces of Emacs in the place of the names of captures.  Where two
;; patterns take the same node, the later one holds.  A text with values
;; is given a function in the place of a face, so that a value inside it
;; never has the colour of the text.

;;; Code:

(require 'treesit)

;; Emacs 30 and later have it, and guess it where a mode sets none.
(defvar treesit-primary-parser)

(defgroup cotl nil
  "The language cotl."
  :group 'languages
  :prefix "cotl-")

(defcustom cotl-ts-mode-indent-offset 2
  "How many columns a line stands further in than the bracket that holds it."
  :type 'integer
  :safe #'integerp
  :group 'cotl)

(defvar cotl-ts-mode--syntax-table
  (let ((table (make-syntax-table)))
    (modify-syntax-entry ?# "<" table)
    (modify-syntax-entry ?\n ">" table)
    (modify-syntax-entry ?\" "\"" table)
    (modify-syntax-entry ?' "\"" table)
    (modify-syntax-entry ?_ "_" table)
    ;; The marks between two values.  The table of Emacs takes them for
    ;; parts of a name, and then `a-b' is one name.
    (dolist (mark '(?+ ?- ?* ?/ ?% ?< ?> ?= ?| ?&))
      (modify-syntax-entry mark "." table))
    table)
  "The syntax table of `cotl-ts-mode': comments, quotes, names and marks.")

(defun cotl-ts-mode--pattern-quote-p (position)
  "Whether the quote at POSITION opens a pattern, `re'...'', and no text."
  (save-excursion
    (goto-char position)
    (looking-back "\\_<re" (line-beginning-position))))

(defun cotl-ts-mode--syntax-propertize (start end)
  "Take a backslash for itself in the texts in single quotes from START to END.
Such a text holds every character as it is written, so a backslash before
its closing quote does not keep the text open.  In a pattern, `re'...'',
a backslash does go with the character after it."
  (goto-char start)
  (while (search-forward "\\" end t)
    (let ((state (save-excursion (syntax-ppss (match-beginning 0)))))
      (when (and (eq (nth 3 state) ?')
                 (not (cotl-ts-mode--pattern-quote-p (nth 8 state))))
        (put-text-property (match-beginning 0) (match-end 0)
                           'syntax-table (string-to-syntax "."))))))

;; The patterns: made by editors/queries.cotl from highlights.scm.
(defconst cotl-ts-mode--queries
  '((comment . "(comment) @font-lock-comment-face")
    (variable . "(name) @font-lock-variable-use-face
(let name: (word) @font-lock-variable-use-face)
(keep name: (word) @font-lock-variable-use-face)
(set name: (word) @font-lock-variable-use-face)
(for name: (word) @font-lock-variable-use-face)
(each name: (word) @font-lock-variable-use-face)
(built_list name: (word) @font-lock-variable-use-face)
(built_record name: (word) @font-lock-variable-use-face)
(search name: (word) @font-lock-variable-use-face)
(as name: (word) @font-lock-variable-use-face)")
    (constant . "(use name: (word) @font-lock-constant-face)
(place place: (word) @font-lock-constant-face)")
    (definition . "(function name: (word) @font-lock-function-name-face)
(action name: (word) @font-lock-function-name-face)
(declaration name: (word) @font-lock-type-face)")
    (function . "(call action: (name) @font-lock-function-call-face)
(function_call function: (name) @font-lock-function-call-face)")
    (variable . "(parameter name: (word) @font-lock-variable-name-face)
(function_given name: (word) @font-lock-variable-name-face)
(argument name: (word) @font-lock-variable-name-face)")
    (property . "(field key: (word) @font-lock-property-use-face)
(field_access field: (word) @font-lock-property-use-face)
(member name: (word) @font-lock-property-use-face)")
    (constant . "(trigger event: (name) @font-lock-constant-face)
(lines events: (name) @font-lock-constant-face)")
    (type . "(type [\"text\" \"int\" \"num\" \"duration\" \"time\" \"bytes\" \"bool\" \"list\" \"words\" \"any\" \"record\"] @font-lock-type-face)
(type (name (word) @font-lock-type-face .))
(declaration one_of: (name (word) @font-lock-type-face .))
(part case: (name (word) @font-lock-type-face .))
(value_part case: (name (word) @font-lock-type-face .))")
    (string . "(text) @font-lock-string-face
(text_with_values) @cotl-ts-mode--text-with-values
(bytes) @font-lock-string-face")
    (string-interpolation . "(value_in_text \"{\" @font-lock-misc-punctuation-face \"}\" @font-lock-misc-punctuation-face)")
    (escape-sequence . "(escape) @font-lock-escape-face")
    (string . "(pattern) @font-lock-regexp-face")
    (number . "(number) @font-lock-number-face
(duration) @font-lock-number-face")
    (constant . "(true) @font-lock-constant-face
(false) @font-lock-constant-face
(none) @font-lock-constant-face")
    (keyword . "[\"place\" \"pack\" \"lines\" \"let\" \"keep\" \"set\" \"on\" \"held\" \"every\" \"mode\" \"single\" \"restart\" \"queue\" \"parallel\" \"when\" \"example\" \"given\" \"gives\" \"fails\" \"keeps\" \"wait\" \"until\" \"up\" \"to\" \"defer\" \"pass\" \"retry\" \"as\" \"concurrent\"] @font-lock-keyword-face
[\"fn\" \"action\"] @font-lock-keyword-face
(declaration \"record\" @font-lock-keyword-face)
\"use\" @font-lock-keyword-face
(use \"as\" @font-lock-keyword-face)
(only \"only\" @font-lock-keyword-face)
[\"if\" \"then\" \"else\" \"match\"] @font-lock-keyword-face
[\"for\" \"while\" \"each\" \"in\" \"where\" \"take\" (break) (continue)] @font-lock-keyword-face
[\"return\" (stop)] @font-lock-keyword-face
\"fail\" @font-lock-keyword-face
[\"and\" \"or\" \"not\" \"starts\" \"ends\" \"matches\" \"all\" \"count\" \"first\"] @font-lock-keyword-face
(search what: \"any\" @font-lock-keyword-face)
(test compare: \"in\" @font-lock-keyword-face)")
    (operator . "[\"==\" \"!=\" \"<\" \"<=\" \">\" \">=\" \"??\" \"+\" \"-\" \"*\" \"/\" \"%\" \"=\" \"+=\" \"=>\" \"|\"] @font-lock-operator-face")
    (bracket . "[\"(\" \")\" \"[\" \"]\" \"{\" \"}\"] @font-lock-bracket-face")
    (delimiter . "[\",\" \":\" \";\" \".\"] @font-lock-delimiter-face"))
  "The patterns of the highlighting, each with its feature, in their order.")

(defconst cotl-ts-mode--levels
  '((comment definition)
    (keyword string type)
    (constant escape-sequence number string-interpolation)
    (bracket delimiter function operator property variable))
  "The features of the highlighting, by the level that turns them on.")
;; The end of what is made.

(defun cotl-ts-mode--text-with-values (node override start end &rest _)
  "Give the face of a text to NODE, a text with values, but for its values.
OVERRIDE, START and END are what `treesit-fontify-with-override' takes."
  (let ((from (treesit-node-start node)))
    (dolist (value (treesit-filter-child
                    node (lambda (child)
                           (equal (treesit-node-type child) "value_in_text"))))
      (treesit-fontify-with-override
       from (treesit-node-start value) 'font-lock-string-face override start end)
      (setq from (treesit-node-end value)))
    (treesit-fontify-with-override
     from (treesit-node-end node) 'font-lock-string-face override start end)))

(defvar cotl-ts-mode--font-lock-settings
  (apply #'treesit-font-lock-rules
         (mapcan (lambda (pattern)
                   (list :language 'cotl
                         :feature (car pattern)
                         :override t
                         (cdr pattern)))
                 cotl-ts-mode--queries))
  "The highlighting of `cotl-ts-mode', in the order of the patterns.")

(defvar cotl-ts-mode--holders
  (rx bos
      (or "file" "block" "parameters" "function_call" "only" "list" "built_list"
          "record" "built_record" "round" "match" "match_value")
      eos)
  "The nodes that hold items, steps or the elements of a bracket.")

(defun cotl-ts-mode--holds-p (node)
  "Whether NODE holds items, steps or the elements of a bracket.
`treesit-node-match-p' says the same, and Emacs 29 has none."
  (string-match-p cotl-ts-mode--holders (treesit-node-type node)))

(defun cotl-ts-mode--beginning (_node parent _bol)
  "The first character of the line that a line inside PARENT is indented from.
What a bracket holds stands a step further in than the line of the bracket.
Any other line goes on with an item, a step or an element, and stands a step
further in than the line on which that one begins."
  (let ((part parent) (above (treesit-node-parent parent)))
    (unless (cotl-ts-mode--holds-p part)
      (while (and above (not (cotl-ts-mode--holds-p above)))
        (setq part above
              above (treesit-node-parent above))))
    (save-excursion
      (goto-char (treesit-node-start part))
      (back-to-indentation)
      (point))))

(defun cotl-ts-mode--in-text-p (_node _parent bol &rest _)
  "Whether the line at BOL begins inside a text that goes over several lines."
  (nth 3 (save-excursion (syntax-ppss bol))))

(defvar cotl-ts-mode--indent-rules
  `((cotl
     ;; The spaces that such a line begins with are of the text.
     (cotl-ts-mode--in-text-p no-indent 0)
     ((parent-is "\\`file\\'") column-0 0)
     ((node-is ,(rx bos (or "}" "]" ")") eos)) parent-bol 0)
     (catch-all cotl-ts-mode--beginning cotl-ts-mode-indent-offset)))
  "The indentation of `cotl-ts-mode'.")

(defun cotl-ts-mode--item-p (node)
  "Whether NODE is an item of a file, and not the word that begins one.
The word `action' is a node of the tree as well, of the same type as the
action that it begins."
  (treesit-node-check node 'named))

(defun cotl-ts-mode--name (node)
  "The name that NODE gives: of a function, an action or a declared record.
Of a rule it is its events."
  (pcase (treesit-node-type node)
    ((or "function" "action" "declaration")
     (treesit-node-text (treesit-node-child-by-field-name node "name") t))
    ("rule"
     (mapconcat (lambda (trigger)
                  (treesit-node-text
                   (treesit-node-child-by-field-name trigger "event") t))
                (treesit-filter-child
                 node (lambda (child) (equal (treesit-node-type child) "trigger")))
                ", "))))

;;;###autoload
(define-derived-mode cotl-ts-mode prog-mode "cotl"
  "Major mode for files of cotl, on tree-sitter."
  :group 'cotl
  :syntax-table cotl-ts-mode--syntax-table
  (setq-local comment-start "# ")
  (setq-local comment-end "")
  (setq-local comment-start-skip "#+[ \t]*")
  (setq-local indent-tabs-mode nil)
  (setq-local electric-indent-chars
              (append "{}[]()" electric-indent-chars))
  (setq-local syntax-propertize-function #'cotl-ts-mode--syntax-propertize)
  (when (treesit-ready-p 'cotl)
    (setq-local treesit-primary-parser (treesit-parser-create 'cotl))
    (setq-local treesit-font-lock-settings cotl-ts-mode--font-lock-settings)
    (setq-local treesit-font-lock-feature-list cotl-ts-mode--levels)
    (setq-local treesit-simple-indent-rules cotl-ts-mode--indent-rules)
    (setq-local treesit-defun-type-regexp
                (cons (rx bos (or "function" "action" "declaration" "rule") eos)
                      #'cotl-ts-mode--item-p))
    (setq-local treesit-defun-name-function #'cotl-ts-mode--name)
    (setq-local treesit-simple-imenu-settings
                '(("Function" "\\`function\\'" cotl-ts-mode--item-p nil)
                  ("Action" "\\`action\\'" cotl-ts-mode--item-p nil)
                  ("Record" "\\`declaration\\'" cotl-ts-mode--item-p nil)
                  ("Rule" "\\`rule\\'" cotl-ts-mode--item-p nil)))
    (treesit-major-mode-setup)))

;;;###autoload
(add-to-list 'auto-mode-alist '("\\.cotl\\'" . cotl-ts-mode))

;;;###autoload
(add-to-list 'interpreter-mode-alist '("cotl" . cotl-ts-mode))

(defvar eglot-server-programs)

(with-eval-after-load 'eglot
  (add-to-list 'eglot-server-programs '(cotl-ts-mode . ("cotl" "lsp"))))

(provide 'cotl-ts-mode)

;;; cotl-ts-mode.el ends here
