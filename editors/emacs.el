;;; emacs.el --- What Emacs does with files of cotl  -*- lexical-binding: t; -*-

;;; Commentary:

;; What `check.py' beside this file asks of an Emacs that has loaded the mode
;; and finds the parser of the grammar and the tool:
;;
;;   emacs --batch -Q -l emacs/cotl-ts-mode.el -l emacs.el -f cotl-check-said LIST OUT
;;   emacs --batch -Q -l emacs/cotl-ts-mode.el -l emacs.el -f cotl-check-kept FOLDER OUT
;;
;; `cotl-check-said' says of each file of LIST what the mode takes its bytes
;; for, in the lines of `vim.lua': a line with the path, and under it a line
;; for each run of bytes that has a face, with where it begins, where it ends
;; and the face.
;;
;; `cotl-check-kept' says, a line for each, what Emacs does with the files
;; that the check has put into FOLDER: the mode that it opens each in, the
;; items that it finds, the face of a value in a text, how it writes a
;; comment, what it takes a mark beside a name and a backslash in single
;; quotes for, how it indents the files that `list' names after every line of
;; them has lost its indentation, and what Eglot has from `cotl lsp' for a
;; file with a finding.  The check knows what each line is to be, but for the
;; first, which is the version of the Emacs.

;;; Code:

(require 'cl-lib)
(require 'eglot)
(require 'flymake)
(require 'imenu)

(defun cotl-check--lines (path)
  "The lines of the file at PATH."
  (with-temp-buffer
    (insert-file-contents path)
    (split-string (buffer-string) "\n" t)))

(defun cotl-check--write (lines path)
  "Write LINES, each with its end, into the file at PATH."
  (let ((coding-system-for-write 'utf-8-unix))
    (with-temp-file path
      (dolist (line lines)
        (insert line "\n")))))

(defun cotl-check-said ()
  "Say of each file of a list what the mode takes its bytes for."
  (let ((list (pop command-line-args-left))
        (out (pop command-line-args-left))
        (coding-system-for-read 'utf-8-unix)
        (lines nil))
    (dolist (path (cotl-check--lines list))
      (with-temp-buffer
        (insert-file-contents path)
        (cotl-ts-mode)
        (font-lock-ensure)
        (push path lines)
        (let ((at (point-min)))
          (while (< at (point-max))
            (let ((next (or (next-single-property-change at 'face) (point-max)))
                  (face (get-text-property at 'face)))
              (when face
                (push (format "  %d %d %s"
                              (1- (position-bytes at)) (1- (position-bytes next)) face)
                      lines))
              (setq at next))))))
    (cotl-check--write (nreverse lines) out)))

(defun cotl-check--items (index)
  "The items of INDEX, an index of Imenu: each kind with its names."
  (mapconcat (lambda (kind)
               (format "%s %s" (car kind)
                       (mapconcat (lambda (item)
                                    (if (imenu--subalist-p item)
                                        (format "%s(%d)" (car item) (length (cdr item)))
                                      (car item)))
                                  (cdr kind) " | ")))
             index "; "))

(defun cotl-check--wait (done)
  "Take what the server says until DONE gives a value, for ten seconds at most."
  (let ((rounds 0))
    (while (and (< rounds 100) (not (funcall done)))
      (accept-process-output nil 0.1)
      (setq rounds (1+ rounds)))
    (funcall done)))

(defun cotl-check--line (number)
  "The text of the line NUMBER of the buffer."
  (save-excursion
    (goto-char (point-min))
    (forward-line (1- number))
    (buffer-substring-no-properties (line-beginning-position) (line-end-position))))

(defun cotl-check--open-p (number)
  "Whether a text is open still at the end of the line NUMBER of the buffer."
  (save-excursion
    (goto-char (point-min))
    (forward-line (1- number))
    (nth 3 (syntax-ppss (line-end-position)))))

(defun cotl-check--marks ()
  "Say what the mode takes a mark beside a name and a backslash in quotes for."
  (with-temp-buffer
    (insert "let a = b-c\nlet d = re'\\''\nlet e = 'C:\\dir\\'\n")
    (cotl-ts-mode)
    (goto-char (point-min))
    (search-forward "b")
    (list (format "the name before a mark: %s" (thing-at-point 'symbol t))
          (format "a pattern in single quotes with a quote in it: %s"
                  (if (cotl-check--open-p 2) "goes on" "ends"))
          (format "a text in single quotes that ends with a backslash: %s"
                  (if (cotl-check--open-p 3) "goes on" "ends")))))

(defun cotl-check--indented (list)
  "Say how many files of LIST Emacs indents as they were, from no indentation.
A line that begins inside a text keeps its spaces, which are of the text."
  (let ((same 0) (all 0) (other nil))
    (dolist (path (cotl-check--lines list))
      (with-temp-buffer
        (insert-file-contents path)
        (let ((before (buffer-string)) (inhibit-message t) (spaces nil))
          (cotl-ts-mode)
          (goto-char (point-min))
          (while (re-search-forward "^[ \t]+" nil t)
            (let ((from (match-beginning 0)) (to (match-end 0)))
              (unless (nth 3 (save-excursion (syntax-ppss from)))
                (push (cons from to) spaces))))
          ;; They are taken out from the end on, and the mode is told of it once.
          (fundamental-mode)
          (dolist (of spaces)
            (delete-region (car of) (cdr of)))
          (cotl-ts-mode)
          (indent-region (point-min) (point-max))
          (setq all (1+ all))
          (if (equal before (buffer-string))
              (setq same (1+ same))
            (push (format "indentation: %s is not as it was" path) other)))))
    (nreverse (cons (format "indentation: %d of %d files as they were" same all)
                    other))))

(defun cotl-check--eglot (path)
  "Say what Eglot has from the server for the file at PATH, which has a finding."
  (let ((lines nil) (eglot-sync-connect 10) (eglot-autoshutdown t))
    (cl-flet ((say (&rest words) (push (apply #'format words) lines)))
      ;; In a window, as a file that is written is: Flymake waits with the
      ;; findings of a buffer that is shown nowhere.
      (switch-to-buffer (find-file-noselect path))
      (progn
        (say "eglot: %s" (mapconcat #'identity (nth 3 (eglot--guess-contact)) " "))
        (apply #'eglot (eglot--guess-contact))
        (say "eglot: %s"
             (if (and (eglot-current-server) (eglot-managed-p)) "connected" "not connected"))
        (cotl-check--wait #'flymake-diagnostics)
        (dolist (found (flymake-diagnostics))
          (say "diagnostic: %s at %d: %s"
               (flymake-diagnostic-type found)
               (1- (flymake-diagnostic-beg found))
               (car (split-string (flymake-diagnostic-text found) "\n"))))
        ;; What the server tells of a name, and what it offers after a dot.
        (goto-char (point-min))
        (search-forward "out.pr")
        (let ((hover (jsonrpc-request (eglot-current-server) :textDocument/hover
                                      (eglot--TextDocumentPositionParams))))
          (say "hover: %s"
               (seq-find (lambda (line) (not (string-prefix-p "```" line)))
                         (split-string
                          (plist-get (plist-get hover :contents) :value) "\n"))))
        (goto-char (point-min))
        (search-forward "out.")
        (let ((found (eglot-completion-at-point)))
          (say "completion: %s"
               (mapconcat #'substring-no-properties
                          (sort (all-completions "" (nth 2 found)) #'string<) " ")))
        ;; The fix of the finding, put in: no finding is left.
        (let ((actions (eglot-code-actions (point-min) (point-max))))
          (say "actions: %s"
               (mapconcat (lambda (action) (plist-get action :title)) actions "; "))
          (when actions
            (eglot-execute (eglot-current-server) (car actions))))
        (say "fixed: %s" (cotl-check--line 2))
        ;; Eglot tells the server of a change when Emacs has nothing to do, which
        ;; is never so here, and before the next thing that it asks of the server.
        (say "actions after the fix: %d"
             (length (eglot-code-actions (point-min) (point-max))))
        (cotl-check--wait (lambda () (null (flymake-diagnostics))))
        (say "diagnostics after the fix: %d" (length (flymake-diagnostics)))
        (set-buffer-modified-p nil)
        (eglot-shutdown (eglot-current-server))))
    (nreverse lines)))

(defun cotl-check--places (found)
  "The places of FOUND, which Xref has: the file and the line of each."
  (let ((places
         (mapcar (lambda (item)
                   (let ((location (xref-item-location item)))
                     (format "%s %d"
                             (file-name-nondirectory (xref-location-group location))
                             (xref-location-line location))))
                 found)))
    (mapconcat #'identity (sort places #'string<) ", ")))

(defun cotl-check--names (path lib)
  "Say what Eglot has of the name `double' in the file at PATH, which LIB gives."
  (let ((lines nil) (eglot-sync-connect 10) (eglot-autoshutdown t)
        (eglot-confirm-server-edits nil))
    (cl-flet ((say (&rest words) (push (apply #'format words) lines)))
      (switch-to-buffer (find-file-noselect path))
      (apply #'eglot (eglot--guess-contact))
      (goto-char (point-min))
      (search-forward "dou")
      ;; Where it is given and where it is used, by the backend of Xref that Eglot is.
      (let* ((backend (xref-find-backend))
             (name (xref-backend-identifier-at-point backend)))
        (say "given: %s" (cotl-check--places (xref-backend-definitions backend name)))
        (say "uses: %s" (cotl-check--places (xref-backend-references backend name))))
      ;; A name that the file has already is refused, and the server says why.
      (say "refused: %s"
           (condition-case refused
               (progn (eglot-rename "size") "nothing")
             (jsonrpc-error (alist-get 'jsonrpc-error-message (cddr refused)))))
      (eglot-rename "twice")
      (say "renamed: %s | %s"
           (with-current-buffer (find-buffer-visiting lib) (cotl-check--line 2))
           (cotl-check--line 2))
      (dolist (buffer (list (find-buffer-visiting lib) (current-buffer)))
        (with-current-buffer buffer (set-buffer-modified-p nil)))
      (eglot-shutdown (eglot-current-server)))
    (nreverse lines)))

(defun cotl-check--layout (path)
  "Say the lines of the file at PATH once Eglot had the server lay it out."
  (let ((eglot-sync-connect 10) (eglot-autoshutdown t))
    (switch-to-buffer (find-file-noselect path))
    (apply #'eglot (eglot--guess-contact))
    ;; Whatever the buffer is set to for tabs, the layout is one.
    (setq-local indent-tabs-mode t tab-width 8)
    (eglot-format-buffer)
    (prog1 (list (format "laid out: %s"
                         (string-join (split-string (buffer-string) "\n" t) " | ")))
      (set-buffer-modified-p nil)
      (eglot-shutdown (eglot-current-server)))))

(defun cotl-check-kept ()
  "Say what Emacs does with the files of a folder."
  (let* ((folder (file-name-as-directory (pop command-line-args-left)))
         (out (pop command-line-args-left))
         (coding-system-for-read 'utf-8-unix)
         (make-backup-files nil)
         (create-lockfiles nil)
         (lines nil))
    (cl-flet ((say (&rest words) (push (apply #'format words) lines)))
      (say "version: %s" emacs-version)
      (say "tree-sitter: %s" (if (treesit-ready-p 'cotl t) "ready" "not ready"))
      (dolist (name '("items.cotl" "script" "other"))
        (with-current-buffer (find-file-noselect (concat folder name))
          (say "%s: %s" name major-mode)))
      (with-current-buffer (find-file-noselect (concat folder "items.cotl"))
        (say "items: %s" (cotl-check--items (funcall imenu-create-index-function)))
        (goto-char (point-min))
        (search-forward "out.print")
        (beginning-of-defun)
        (say "the item around a step: %s" (treesit-defun-name (treesit-defun-at-point)))
        (font-lock-ensure)
        (goto-char (point-min))
        (search-forward "f\"{count")
        (say "a text with values: %s, and a value in it: %s"
             (get-text-property (- (point) 7) 'face)
             (get-text-property (1- (point)) 'face))
        (goto-char (point-min))
        (forward-line 1)
        (comment-region (line-beginning-position) (line-end-position))
        (say "comment: %s" (cotl-check--line 2))
        (uncomment-region (line-beginning-position) (line-end-position))
        (say "comment taken off: %s" (cotl-check--line 2))
        (set-buffer-modified-p nil))
      (dolist (line (cotl-check--marks))
        (say "%s" line))
      (dolist (line (cotl-check--indented (concat folder "list")))
        (say "%s" line))
      (dolist (line (cotl-check--eglot (concat folder "wrong.cotl")))
        (say "%s" line))
      (dolist (line (cotl-check--names (concat folder "user.cotl")
                                       (concat folder "lib.cotl")))
        (say "%s" line))
      (dolist (line (cotl-check--layout (concat folder "loose.cotl")))
        (say "%s" line)))
    (cotl-check--write (nreverse lines) out)))

;;; emacs.el ends here
