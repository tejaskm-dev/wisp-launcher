import { closeLegal, closeReport, useLegalWindows } from "../../state/legal";
import { LegalReader } from "./LegalReader";
import { ReportDialog } from "./ReportDialog";

/** The windows that can open over any page: the policy and the terms, and reporting someone. */
export default function LegalWindows() {
  const { reading, reporting } = useLegalWindows();
  return (
    <>
      <ReportDialog about={reporting} onClose={closeReport} />
      <LegalReader reading={reading} onClose={closeLegal} />
    </>
  );
}
