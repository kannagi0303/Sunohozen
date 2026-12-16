export interface LyricWordTiming {
  text: string;
  start_s: number;
  end_s: number;
}

export interface LyricLineTiming {
  text: string;
  section?: string;
  start_s: number;
  end_s: number;
  words: LyricWordTiming[];
}

export interface LyricsTiming {
  lines: LyricLineTiming[];
}

export interface SiteCover {
  src: string;
  selected: boolean;
}

export interface SiteSong {
  uid: string;
  title: string;
  created_at: string;
  caption: string;
  lyric: string;
  cover: string | null;
  covers: SiteCover[];
  audio: string | null;
  lyrics_timing: LyricsTiming | null;
}

export interface SiteVersion {
  kind: "language" | "style";
  label: string;
  song: SiteSong;
  variants: SiteVersion[];
}

export interface SiteWork {
  primary: SiteSong;
  variants: SiteVersion[];
}

export interface SiteLibrary {
  works: SiteWork[];
}
