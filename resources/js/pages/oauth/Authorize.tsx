import { Consent } from '@/features/connect/Consent';
import type { ConsentProps } from '@/features/connect/Consent';

export default function Authorize(props: ConsentProps) {
    return <Consent {...props} />;
}
