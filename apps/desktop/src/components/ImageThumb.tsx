// An image attachment's thumbnail, shared by the note's attachments and
// the search results that matched a note by one of its images (phase 20,
// deliverable 3c).
import { useEffect, useState } from "react";
import { Icon } from "../ui";
import { useApi } from "../lib/context";
import { useT } from "../i18n";

/**
 * An image's thumbnail, read from the vault as its clean copy and shown from
 * memory: the bytes become a `blob:` address that lives only while the
 * thumbnail is on screen, never a file on disk. Until it is read (or when
 * it cannot be) an image icon stands in its place.
 */
export function ImageThumb({ id, name, side }: { id: string; name: string; side: number }) {
  const api = useApi();
  const { t } = useT();
  const [url, setUrl] = useState<string | null>(null);
  useEffect(() => {
    let current = true;
    let made: string | null = null;
    api.attachmentView(id).then(
      (bytes) => {
        if (!current) return;
        made = URL.createObjectURL(new Blob([bytes], { type: "image/png" }));
        setUrl(made);
      },
      // A thumbnail that cannot be read leaves the icon: the file is still
      // there, and saving a copy says what went wrong.
      () => undefined,
    );
    return () => {
      current = false;
      if (made) URL.revokeObjectURL(made);
      setUrl(null);
    };
  }, [api, id]);
  if (!url) return <Icon name="image" size={18} />;
  return (
    <img
      src={url}
      alt={t("attachments:image_alt", { name })}
      style={{ width: side, height: side, objectFit: "cover", borderRadius: 4, flexShrink: 0 }}
    />
  );
}
