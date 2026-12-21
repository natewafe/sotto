import SottoMark from "./SottoMark";

/** The app's small mark. */
const BrandMark = (props: {
  width?: number | string;
  height?: number | string;
  size?: number | string;
  className?: string;
}) => <SottoMark {...props} />;

export default BrandMark;
