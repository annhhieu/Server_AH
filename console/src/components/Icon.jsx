export default function Icon({ name, filled = false, size = 22, className = "" }) {
  return (
    <span
      className={`material-symbols-outlined ico ${className}`}
      style={{
        fontSize: size,
        fontVariationSettings: filled ? "'FILL' 1" : "'FILL' 0",
      }}
      aria-hidden
    >
      {name}
    </span>
  );
}
