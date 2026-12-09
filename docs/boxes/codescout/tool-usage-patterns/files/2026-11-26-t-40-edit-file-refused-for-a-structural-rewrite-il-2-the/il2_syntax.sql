-- how often edit_file wrote a file with a syntax error, overall and right after an IL-2 refusal
SELECT 'edit_file calls (success)' k, COUNT(*) n FROM tool_calls WHERE tool_name='edit_file' AND outcome='success' AND date(called_at) >= '2026-11-10';
SELECT 'edit_file with syntax warning' k, COUNT(*) n FROM tool_calls
 WHERE tool_name='edit_file' AND outcome='success' AND date(called_at) >= '2026-11-10'
   AND output_json LIKE '%syntax error detected after edit%';
SELECT 'edit_code calls (success)' k, COUNT(*) n FROM tool_calls WHERE tool_name='edit_code' AND outcome='success' AND date(called_at) >= '2026-11-10';
SELECT 'edit_code refused for syntax (restored)' k, COUNT(*) n FROM tool_calls
 WHERE tool_name='edit_code' AND err_family='edit_would_break_syntax' AND date(called_at) >= '2026-11-10';
-- warnings in the retry that follows an il2 refusal (same session, next 3 calls, same tool)
SELECT 'edit_file retry after il2 with syntax warning' k, COUNT(DISTINCT b.id) n
FROM tool_calls a JOIN tool_calls b ON b.session_id=a.session_id AND b.id>a.id AND b.id<=a.id+6
WHERE a.err_family='il2_structural_edit' AND date(a.called_at) >= '2026-11-10'
  AND b.tool_name='edit_file' AND b.outcome='success' AND b.output_json LIKE '%syntax error detected after edit%';
