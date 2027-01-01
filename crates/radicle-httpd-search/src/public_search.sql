SELECT rid, kind, title
FROM heartwood.search_documents
WHERE tsv @@ websearch_to_tsquery('english', $1)
  AND visibility = 'public'
