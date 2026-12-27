;;; ispell.scm --- check the spelling of words -*- scheme -*-

;; Emacs の ispell.el と flyspell.el に当たるもの. 起動のときに読む (core/src/scheme/loadup.rs).
;; 語が正しいかは, 外のプログラム (aspell, ispell, hunspell のどれか) に聞く. 結果は核の表が覚え (`spelling-record`),
;; Flyspell モードのバッファでは, 誤りと覚えた語に下線を引く (core/src/spell.rs).
;; Emacs の Flyspell モードは, 語を打ち終えるたびに調べる. ここは, 入力が 1 秒止まるたびに, まだ調べていない語をまとめて調べる.

;;; 外のプログラム

(define ispell-program-name #f
  "Program that checks the spelling: aspell, ispell, hunspell or a path to one of them.
If it is #f, the first of these that is installed is used.")

(define ispell-dictionary #f
  "Name of the dictionary to use, or #f for the default dictionary of the program.
If the program has no dictionary for the language of the environment, \"en\" is used.")

(define ispell--fallback-dictionary #f
  "The dictionary used in place of the default one, when the program has none for the language.")

(define ispell--accepted '()
  "The words accepted for this session with `a' in `ispell-word'.")

(define (ispell--program)
  "Return the program that checks the spelling, or signal an error."
  (or ispell-program-name
      (let loop ((names '("aspell" "ispell" "hunspell")))
        (cond ((null? names) (user-error "No spelling checker is installed (aspell, ispell or hunspell)"))
              ((equal? (car (call-shell-command (string-append "command -v " (car names)) #f #f)) 0)
               (set! ispell-program-name (car names))
               (car names))
              (else (loop (cdr names)))))))

(define (ispell--kind)
  "Return the kind of the spelling checker as a string: aspell, hunspell or ispell."
  (let ((name (file-name-nondirectory (ispell--program))))
    (cond ((string-prefix? "aspell" name) "aspell")
          ((string-prefix? "hunspell" name) "hunspell")
          (else "ispell"))))

(define (ispell--try mode input dictionary)
  "Run the spelling checker with the argument MODE and the text INPUT.  Return (CODE OUTPUT).
DICTIONARY is the name of the dictionary, or #f."
  (let ((kind (ispell--kind)))
    (call-shell-command
     (string-append
      (shell-quote-argument (ispell--program))
      (cond ((equal? kind "aspell") " --encoding=utf-8")
            ((equal? kind "hunspell") " -i UTF-8")
            (else ""))
      (if dictionary (string-append " -d " (shell-quote-argument dictionary)) "")
      " "
      (if (and (equal? kind "aspell") (equal? mode "-l")) "list" mode))
     input
     #f)))

(define (ispell--run mode input)
  "Run the spelling checker with the argument MODE and the text INPUT, and return its output."
  (let* ((dictionary (or ispell-dictionary ispell--fallback-dictionary))
         (result (ispell--try mode input dictionary)))
    (cond ((equal? (car result) 0) (cadr result))
          (dictionary (error "%s: %s" (ispell--program) (string-trim (cadr result))))
          (else
           (set! ispell--fallback-dictionary "en")
           (condition-case e
               (ispell--run mode input)
             (error
              (set! ispell--fallback-dictionary #f)
              (error "%s: %s" (ispell--program) (string-trim (cadr result)))))))))

(define (ispell--lines words prefix)
  "Return WORDS as the lines of a text, each after PREFIX."
  (apply string-append (map (lambda (word) (string-append prefix word "\n")) words)))

(define (ispell--learn words)
  "Ask the spelling checker about WORDS and record which of them are correct."
  (when (pair? words)
    (let* ((bad (split-string (ispell--run "-l" (ispell--lines words "")) "\n"))
           (incorrect (filter (lambda (word) (member word bad)) words)))
      (spelling-record words #t)
      (spelling-record incorrect #f)
      (spelling-record ispell--accepted #t))))

(define (ispell--suggestions word)
  "Return the list of the words that may replace WORD, or #t if WORD is correct."
  (if (member word ispell--accepted)
      #t
      (let* ((lines (split-string (ispell--run "-a" (ispell--lines (list word) "^")) "\n"))
             (wrong (filter (lambda (line) (or (string-prefix? "& " line) (string-prefix? "# " line)
                                               (string-prefix? "? " line)))
                            lines)))
        (if (null? wrong)
            #t
            (let ((match (regexp-match "^[&?] [^:]*: (.*)$" (car wrong))))
              (if match (split-string (cadr match) ", ") '()))))))

(define (ispell--insert-word word)
  "Put WORD in the personal dictionary."
  (ispell--run "-a" (string-append "*" word "\n#\n"))
  (spelling-record (list word) #t))

;;; 1 つの語を直す

(define ispell--command-keys '(" " "i" "a" "A" "r" "R" "?" "x" "X" "q" "u" "m")
  "The keys that are commands in the spelling choices, so they are not used for the choices.")

(define (ispell--choices words)
  "Return a list of (KEY WORD) for WORDS.  The keys are the characters from 0 on that are not commands."
  (let loop ((code 48) (left words) (choices '()))
    (if (or (null? left) (> code 126))
        (reverse choices)
        (let ((key (char-to-string code)))
          (if (member key ispell--command-keys)
              (loop (+ code 1) left choices)
              (loop (+ code 1) (cdr left) (cons (list key (car left)) choices)))))))

(define (ispell--show-choices choices)
  "Show the CHOICES, a list of (KEY WORD), in the *Choices* buffer in another window."
  (let ((width (max 20 (- (window-width) 4))))
    (with-current-buffer (get-buffer-create "*Choices*")
      (erase-buffer)
      (for-each (lambda (choice)
                  (let ((text (format "(%s) %s  " (car choice) (cadr choice))))
                    (if (> (+ (current-column) (string-length text)) width) (insert "\n"))
                    (insert text)))
                choices)
      (goto-char (point-min))))
  (display-buffer "*Choices*"))

(define ispell--help
  "DIGIT: replace; SPC: leave unchanged; a: accept for this session; i, u: put in the dictionary (u: in lower case); m: edit and put in the dictionary; r: type a replacement; R: replace everywhere; x: exit; X, q: stop here"
  "The help text for the keys of the spelling choices.")

(define (ispell--read-choice word choices)
  "Read what to do with WORD, whose CHOICES are a list of (KEY REPLACEMENT).
Return #f to leave it, exit, stop, or (REPLACEMENT EVERYWHERE)."
  (let loop ((prompt "C-h or ? for more options; SPC to leave unchanged, Character to replace word"))
    (let* ((key (condition-case e (read-key prompt) (quit "X")))
           (choice (assoc key choices)))
      (cond (choice (list (cadr choice) #f))
            ((member key '(" " "SPC")) #f)
            ((member key '("a" "A"))
             (set! ispell--accepted (cons word ispell--accepted))
             (spelling-record (list word) #t)
             #f)
            ((equal? key "i") (ispell--insert-word word) #f)
            ((equal? key "u")
             (ispell--insert-word (downcase word))
             (spelling-record (list word) #t)
             #f)
            ((equal? key "m") (ispell--insert-word (read-string "Insert: " word)) #f)
            ((equal? key "r") (list (read-string "Replacement for: " word) #f))
            ((equal? key "R")
             (list (read-string (format "Query-replacement for %s: " word) word) #t))
            ((equal? key "x") 'exit)
            ((member key '("X" "q" "C-g")) 'stop)
            ((member key '("?" "C-h")) (loop ispell--help))
            (else (loop prompt))))))

(define (ispell--ask word start end)
  "Show the suggestions for WORD, between START and END, and do what the user chooses.
Return the position after the word, exit or stop."
  (let* ((suggestions (ispell--suggestions word))
         (words (if (pair? suggestions) suggestions '()))
         (choices (ispell--choices words))
         (configuration (current-window-configuration))
         (pattern (format "\\<%s\\>" (regexp-quote (buffer-substring start end)))))
    (goto-char end)
    (let ((answer (unwind-protect
                      (begin
                        (highlight-regexp pattern 'isearch 0 #f #f)
                        (ispell--show-choices choices)
                        (ispell--read-choice word choices))
                    (unhighlight-regexp pattern)
                    (set-window-configuration configuration)
                    (if (get-buffer "*Choices*") (kill-buffer "*Choices*")))))
      (cond ((pair? answer)
             (delete-region start end)
             (goto-char start)
             (insert (car answer))
             (let ((after (point)))
               (if (cadr answer) (ispell--replace-everywhere word (car answer)))
               (goto-char after)
               after))
            ((not answer) end)
            (else answer)))))

(define (ispell--replace-everywhere word replacement)
  "Replace WORD with REPLACEMENT in the rest of the buffer, asking for each one."
  (query-replace word replacement #t))

(define-command (ispell-word)
  "Check the spelling of the word under or before the cursor.
If it is not in the dictionary, show the possible corrections and read a key that chooses one.
If the region is active, check all the words in it."
  (if (use-region-p)
      (ispell-region (region-beginning) (region-end))
      (let ((place (spelling-word-at (point))))
        (unless place (user-error "No word found to check!"))
        (let ((word (caddr place)))
          (if (eq? (ispell--suggestions word) #t)
              (message "%s is correct" word)
              (let* ((here (point))
                     (length (- (point-max) here))
                     (result (ispell--ask word (car place) (cadr place))))
                (cond ((eq? result 'stop) (goto-char here))
                      ((eq? result 'exit) (goto-char here))
                      ((> here (cadr place)) (goto-char (- (point-max) length))))))))))

;;; 範囲を調べる

(define (ispell--check-region start end)
  "Check the words between START and END one after another.  Return #t if it was not stopped."
  (let ((rest (- (point-max) end)))
    (let loop ((from start))
      (let ((to (- (point-max) rest)))
        (ispell--learn (spelling-unknown-words from to #f #f))
        (let ((place (spelling-next-error from to #f)))
          (if (not place)
              #t
              (let ((result (ispell--ask (caddr place) (car place) (cadr place))))
                (cond ((eq? result 'exit) #f)
                      ((eq? result 'stop) (goto-char (car place)) #f)
                      (else (loop result))))))))))

(define (ispell--check start end name)
  "Check the words between START and END, called NAME in the messages, and return to where point was."
  (let ((marker (point-marker)))
    (message "Spell-checking %s using %s with %s dictionary..."
             name (ispell--kind) (or ispell-dictionary ispell--fallback-dictionary "default"))
    (if (ispell--check-region start end)
        (begin (goto-char (marker-position marker)) (message "Spell-checking %s...done" name))
        (message "Spell-checking stopped"))
    (marker-release marker)))

(define-command (ispell-region . args)
  "Check the spelling of the words in the region.
ARGS is optionally the start and the end."
  (let ((start (if (pair? args) (car args) (region-beginning)))
        (end (if (pair? args) (cadr args) (region-end))))
    (deactivate-mark)
    (ispell--check (min start end) (max start end) "region")))

(define-command (ispell-buffer)
  "Check the spelling of the words in the buffer."
  (ispell--check (point-min) (point-max) (buffer-name)))

(define-command (ispell)
  "Check the spelling of the words in the region if it is active, else in the buffer."
  (if (use-region-p) (ispell-region) (ispell-buffer)))

(define-command (ispell-change-dictionary . args)
  "Use another dictionary to check the spelling.  An empty name means the default dictionary.
ARGS is optionally the name of the dictionary."
  (let ((name (if (pair? args)
                  (car args)
                  (completing-read "Use new dictionary (RET for default, SPC to complete): "
                                   (ispell--dictionaries)))))
    (set! ispell-dictionary (if (equal? name "") #f name))
    (spelling-clear)
    (message "Ispell dictionary set to %s" (or ispell-dictionary "default"))))

(define (ispell--dictionaries)
  "Return the list of the names of the dictionaries, if the program can tell them."
  (if (equal? (ispell--kind) "aspell")
      (filter (lambda (line) (not (equal? line "")))
              (split-string (cadr (call-shell-command
                                   (string-append (shell-quote-argument (ispell--program)) " dicts") #f #f))
                            "\n"))
      '()))

;;; Flyspell モード

(define (flyspell--prog-p)
  "Return true if only the comments and the strings of the current buffer are checked."
  (buffer-minor-mode-p 'flyspell-prog))

(define (flyspell--check skip)
  "Ask about the words of the current buffer that are not known yet.
A word that ends at the position SKIP is left out.  Return true if there were such words."
  (let ((words (spelling-unknown-words (point-min) (point-max) (flyspell--prog-p) skip)))
    (ispell--learn words)
    (pair? words)))

(define (flyspell-tick)
  "Check the new words of the buffers in Flyspell mode.
The word being typed is left out.  Return the number of the buffers that had new words."
  (let ((current (buffer-name)))
    (length
     (filter (lambda (name)
               (with-current-buffer name
                 (and (buffer-minor-mode-p 'flyspell)
                      (condition-case e
                          (flyspell--check (if (equal? name current) (point) #f))
                        (error
                         (flyspell--set #f #f)
                         (message "Flyspell mode disabled: %s" (error-message-string e))
                         #t)))))
             (buffer-list)))))

(define flyspell--keys
  '(("C-," flyspell-goto-next-error) ("C-." flyspell-auto-correct-word) ("C-;" flyspell-auto-correct-previous-word)
    ("C-c $" flyspell-correct-word-before-point))
  "The keys of Flyspell mode.")

(define (flyspell--set on prog)
  "Turn Flyspell mode of the current buffer on if ON is true, else off.
PROG true means that only the comments and the strings are checked."
  (set-buffer-minor-mode 'flyspell on)
  (set-buffer-minor-mode 'flyspell-prog (and on prog))
  (for-each (lambda (binding) (local-set-key (car binding) (if on (cadr binding) #f))) flyspell--keys))

(define (flyspell--mode args prog label)
  "Turn Flyspell mode on or off for ARGS, like a minor mode command.
PROG true means that only the comments and the strings are checked.  LABEL is the name in the message."
  (let* ((mode (simple--mode-arg args))
         (on (if (eq? mode 'toggle)
                 (not (and (buffer-minor-mode-p 'flyspell) (eq? prog (flyspell--prog-p))))
                 (= mode 1))))
    (if on (ispell--program))
    (flyspell--set on prog)
    (if on (flyspell--check #f))
    (if (null? args)
        (message (if on "%s enabled in current buffer" "%s disabled in current buffer") (translate-message label)))
    on))

(define-command (flyspell-mode . args)
  "Toggle Flyspell mode in the current buffer: underline the words that are not in the dictionary.
ARGS is optionally the argument that turns the mode on or off."
  (flyspell--mode args #f "Flyspell mode"))

(define-command (flyspell-prog-mode . args)
  "Toggle Flyspell mode for the comments and the strings of a program.
ARGS is optionally the argument that turns the mode on or off."
  (flyspell--mode args #t "Flyspell mode"))

(define-command (flyspell-buffer)
  "Check the whole buffer and underline the words that are not in the dictionary."
  (unless (buffer-minor-mode-p 'flyspell) (flyspell--set #t #f))
  (flyspell--check #f)
  (message "Spell checking completed."))

(define-command (flyspell-goto-next-error)
  "Go to the next word that is not in the dictionary, going on from the beginning after the last one."
  (flyspell--check #f)
  (let* ((prog (flyspell--prog-p))
         (place (or (spelling-next-error (min (+ (point) 1) (point-max)) (point-max) prog)
                    (spelling-next-error (point-min) (point-max) prog))))
    (if place (goto-char (car place)) (message "No more miss-spelled word!"))))

(define flyspell--correction #f
  "The state of `flyspell-auto-correct-word': (START END WORDS), where WORDS are the ones to try next.")

(define (flyspell--correct place)
  "Replace the word of PLACE, (START END WORD), with its first suggestion, and remember the others."
  (let* ((word (caddr place)) (suggestions (ispell--suggestions word)))
    (cond ((eq? suggestions #t) (message "%s is correct" word))
          ((null? suggestions) (message "No corrections for %s" word))
          (else (flyspell--replace (car place) (cadr place) (append suggestions (list word)))))))

(define (flyspell--replace start end words)
  "Replace the text between START and END with the first of WORDS, keeping point at its place."
  (let ((after (max 0 (- (point) end))) (word (car words)))
    (delete-region start end)
    (goto-char start)
    (insert word)
    (set! flyspell--correction (list start (point) (append (cdr words) (list word))))
    (goto-char (+ (point) after))
    (message "%s" (string-join words " "))))

(define (flyspell--repeat-p commands)
  "Return true if the last command is one of COMMANDS and the word that it put is still in its place."
  (and flyspell--correction
       (member last-command commands)
       (<= (cadr flyspell--correction) (point-max))
       (equal? (buffer-substring (car flyspell--correction) (cadr flyspell--correction))
               (car (reverse (caddr flyspell--correction))))))

(define-command (flyspell-auto-correct-word)
  "Correct the word at point with the first suggestion; again, with the next one."
  (if (flyspell--repeat-p '(flyspell-auto-correct-word flyspell-auto-correct-previous-word))
      (apply flyspell--replace flyspell--correction)
      (let ((place (spelling-word-at (point))))
        (unless place (user-error "No word found to check!"))
        (flyspell--correct place))))

(define-command (flyspell-auto-correct-previous-word)
  "Correct the last misspelled word before point with the first suggestion; again, with the next one."
  (if (flyspell--repeat-p '(flyspell-auto-correct-previous-word))
      (apply flyspell--replace flyspell--correction)
      (begin
        (flyspell--check #f)
        (let loop ((from (point-min)) (found #f))
          (let ((place (spelling-next-error from (point) (flyspell--prog-p))))
            (cond (place (loop (cadr place) place))
                  (found (flyspell--correct found))
                  (else (message "No more miss-spelled word!"))))))))

(define-command (flyspell-correct-word-before-point)
  "Choose a correction for the word at or before point."
  (ispell-word))

(global-set-key "M-$" 'ispell-word)

(provide 'ispell)
(provide 'flyspell)

;;; ispell.scm ends here
