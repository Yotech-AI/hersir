// A pull request's provider as an icon: GitHub's from Lucide, Bitbucket's drawn as Lucide draws its icons (Lucide has none
// for Bitbucket). HT-70's links and HT-84's rows use it.
import { Github } from "lucide-react";

/** Bitbucket's bucket. */
export function BitbucketIcon({ className }: { className?: string }) {
  return (
    <svg className={className} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={2} strokeLinecap="round" strokeLinejoin="round" aria-hidden>
      <path d="M3 4h18l-2.6 16H5.6z" />
      <path d="M9 9h6l-.9 6H9.9z" />
    </svg>
  );
}

/** GitHub's or Bitbucket's icon. */
export function ProviderIcon({ provider, className }: { provider: string; className?: string }) {
  return provider === "bitbucket" ? <BitbucketIcon className={className} /> : <Github className={className} aria-hidden />;
}
