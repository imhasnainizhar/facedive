import { PlaceholderPage } from '@/components/shell/PlaceholderPage';

type Props = { error: { status: number; message: string } };

export default function Error({ error }: Props) {
    return (
        <PlaceholderPage name={String(error.status)}>
            <p className="mt-2 text-ui text-secondary">{error.message}</p>
        </PlaceholderPage>
    );
}
