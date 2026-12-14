# Problems panel.

problems-title = Problems
problems-close = Close Problems
problems-none = No problems
problems-errors =
    { $count ->
        [one] { $count } error
       *[other] { $count } errors
    }
problems-warnings =
    { $count ->
        [one] { $count } warning
       *[other] { $count } warnings
    }
problems-infos = { $count } info
# Separator between the counts in the summary, e.g. "2 errors, 1 warning".
problems-separator = {", "}
code-a11y-editor = Mermaid code
code-a11y-layout-data = Alpana layout data, read-only
code-a11y-complete = Word completions
code-complete-keyword = keyword
code-complete-identifier = in this diagram
code-quickfix-title = Quick fixes
code-quickfix-none = No fixes available
