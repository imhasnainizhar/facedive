import { Link } from '@inertiajs/react';
import { Button } from '@/components/ui/Button';
import { PlaceholderPage } from '@/components/shell/PlaceholderPage';

export default function Landing() {
    return (
        <PlaceholderPage name="Landing">
            <div className="mt-8 flex gap-2">
                <Link href="/register">
                    <Button variant="primary">Get started</Button>
                </Link>
                <Link href="/login">
                    <Button>Sign in</Button>
                </Link>
            </div>
        </PlaceholderPage>
    );
}
