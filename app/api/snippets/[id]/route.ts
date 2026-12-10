import { dbForRequest, rowToSnippet, captureRevisionIfChanged } from "@/lib/db";
import { NextResponse } from "next/server";
import { LANGUAGES } from "@/lib/languages";
import { parseId, sanitizeTags, sanitizeModel, sanitizeKind, sanitizeColor, sanitizeCollection, sanitizeIcon, readJsonBody, snippetFieldsError, MAX_SNIPPET_BODY_BYTES } from "@/lib/api-utils";

const validLanguages = new Set<string>(LANGUAGES.map((l) => l.value));

export async function PUT(
  request: Request,
  { params }: { params: Promise<{ id: string }> }
) {
  const { id } = await params;
  const numericId = parseId(id);
  if (numericId === null) {
    return NextResponse.json({ error: "Invalid id" }, { status: 400 });
  }
  const db = dbForRequest(request);
  try {
    const parsed = await readJsonBody(request, MAX_SNIPPET_BODY_BYTES);
    if (!parsed.ok) {
      return NextResponse.json({ error: parsed.error }, { status: parsed.status });
    }
    const body = (parsed.body ?? {}) as Record<string, unknown>;
    const fields = body as {
      title: string; description?: string; code: string; language: string;
      tags?: unknown; model?: unknown; kind?: unknown; color?: unknown;
      template?: unknown; collection?: unknown; icon?: unknown;
    };
    const { title, description, code, language, tags, model, kind, color, template, collection, icon } = fields;

    const invalid = snippetFieldsError({ title, code, language, description }, validLanguages);
    if (invalid) {
      return NextResponse.json({ error: invalid }, { status: 400 });
    }

    const sanitizedTags = sanitizeTags(tags);
    const sanitizedModel = sanitizeModel(model);
    const sanitizedKind = sanitizeKind(kind);
    const sanitizedColor = sanitizeColor(color);
    const sanitizedCollection = sanitizeCollection(collection);
    const sanitizedIcon = sanitizeIcon(icon);
    const tagsJson = JSON.stringify(sanitizedTags);

    // Capture the pre-edit state as a revision (unless nothing changed) and
    // apply the update atomically, so history and the live row can't diverge.
    const apply = db.transaction(() => {
      const current = db
        .prepare("SELECT * FROM snippets WHERE id = ?")
        .get(numericId) as Record<string, unknown> | undefined;
      if (!current) return 0;
      captureRevisionIfChanged(db, current, {
        title,
        description: description || "",
        code,
        language,
        tagsJson,
        model: sanitizedModel,
        kind: sanitizedKind,
      });
      const res = db
        .prepare(
          `UPDATE snippets
           SET title = ?, description = ?, code = ?, language = ?, tags = ?, model = ?, kind = ?, color = ?, template = ?, collection = ?, icon = ?, updated_at = datetime('now')
           WHERE id = ?`
        )
        .run(
          title,
          description || "",
          code,
          language,
          tagsJson,
          sanitizedModel,
          sanitizedKind,
          sanitizedColor,
          template === true ? 1 : 0,
          sanitizedCollection,
          sanitizedIcon,
          numericId
        );
      return res.changes;
    });

    const changes = apply();

    if (changes === 0) {
      return NextResponse.json(
        { error: "Snippet not found" },
        { status: 404 }
      );
    }

    const updated = db.prepare("SELECT * FROM snippets WHERE id = ?").get(numericId) as Record<string, unknown>;

    return NextResponse.json(rowToSnippet(updated));
  } catch (error) {
    console.error("Failed to update snippet:", error);
    return NextResponse.json(
      { error: "Failed to update snippet" },
      { status: 500 }
    );
  }
}

// Partial update — currently just the `favorite` (pin) flag.
export async function PATCH(
  request: Request,
  { params }: { params: Promise<{ id: string }> }
) {
  const { id } = await params;
  const numericId = parseId(id);
  if (numericId === null) {
    return NextResponse.json({ error: "Invalid id" }, { status: 400 });
  }
  const db = dbForRequest(request);
  try {
    const parsed = await readJsonBody(request, 64 * 1024);
    if (!parsed.ok) {
      return NextResponse.json({ error: parsed.error }, { status: parsed.status });
    }
    const { favorite } = (parsed.body ?? {}) as { favorite?: unknown };

    if (typeof favorite !== "boolean") {
      return NextResponse.json(
        { error: "favorite (boolean) is required" },
        { status: 400 }
      );
    }

    // Bump updated_at so a pin/unpin wins during sync (newest edit wins).
    const stmt = db.prepare(
      "UPDATE snippets SET favorite = ?, updated_at = datetime('now') WHERE id = ?"
    );
    const result = stmt.run(favorite ? 1 : 0, numericId);

    if (result.changes === 0) {
      return NextResponse.json({ error: "Snippet not found" }, { status: 404 });
    }

    const updated = db
      .prepare("SELECT * FROM snippets WHERE id = ?")
      .get(numericId) as Record<string, unknown>;

    return NextResponse.json(rowToSnippet(updated));
  } catch (error) {
    console.error("Failed to update favorite:", error);
    return NextResponse.json(
      { error: "Failed to update favorite" },
      { status: 500 }
    );
  }
}

export async function DELETE(
  request: Request,
  { params }: { params: Promise<{ id: string }> }
) {
  const { id } = await params;
  const numericId = parseId(id);
  if (numericId === null) {
    return NextResponse.json({ error: "Invalid id" }, { status: 400 });
  }
  const db = dbForRequest(request);
  try {
    // Soft-delete: flag the row as a tombstone and bump updated_at so the
    // deletion propagates to other machines on the next sync. The row itself
    // stays in the database (hidden from every read).
    const stmt = db.prepare(
      "UPDATE snippets SET deleted = 1, updated_at = datetime('now') WHERE id = ? AND deleted = 0"
    );
    const result = stmt.run(numericId);

    if (result.changes === 0) {
      return NextResponse.json(
        { error: "Snippet not found" },
        { status: 404 }
      );
    }

    return NextResponse.json({ success: true });
  } catch (error) {
    console.error("Failed to delete snippet:", error);
    return NextResponse.json(
      { error: "Failed to delete snippet" },
      { status: 500 }
    );
  }
}
