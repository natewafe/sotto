/**
 * Sotto's own mark: a rounded square with a lowercase "s", drawn in the text
 * colour so it works in light and dark themes. Same drawing as the app icon
 * (scripts/gen-sotto-icons.py), as an outline.
 */
const SottoMark = ({
  width,
  height,
  size,
  className,
}: {
  width?: number | string;
  height?: number | string;
  size?: number | string;
  className?: string;
}) => (
  <svg
    width={width ?? size ?? 24}
    height={height ?? size ?? 24}
    viewBox="0 0 512 512"
    fill="none"
    stroke="currentColor"
    strokeLinecap="round"
    strokeLinejoin="round"
    className={className ?? "text-text"}
    aria-hidden="true"
    xmlns="http://www.w3.org/2000/svg"
  >
    <rect x="40" y="40" width="432" height="432" rx="116" strokeWidth="36" />
    <path
      d="M342 188C318 142 176 138 176 212C176 284 340 236 340 312C340 388 190 384 168 330"
      strokeWidth="54"
    />
  </svg>
);

export default SottoMark;
