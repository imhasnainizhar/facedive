import { Link } from '@inertiajs/react';
import { buttonClasses } from '@/components/ui/Button';
import type { Mode } from '@/types';
import { ProductPicture } from './ProductPicture';
import { signUpLabel } from './SiteNav';
import { BRAND_NAME } from '@/brand';

export function Hero({ mode }: { mode: Mode }) {
    return (
        <section className="mx-auto flex w-full max-w-[1440px] flex-col items-center px-11 pt-24 text-center max-[999px]:px-4 max-[700px]:pt-14">
            <h1 className="max-w-[1100px] text-balance text-[clamp(40px,5.6vw,80px)] font-semibold leading-none -tracking-[0.03em]">
                Your week, planned
                <br className="max-[900px]:hidden" /> by an agent you choose.
            </h1>
            <p className="mt-7 max-w-[600px] text-balance text-[20px] leading-7 text-secondary max-[700px]:text-[18px] max-[700px]:leading-[26px]">
                {BRAND_NAME} puts your tasks and events on one calendar and lets an agent plan around them. Use any
                model, or host it yourself.
            </p>
            <div className="mt-8 flex flex-wrap justify-center gap-3">
                <Link href="/register" className={buttonClasses({ variant: 'primary', size: 'lg' })}>
                    {signUpLabel(mode)}
                </Link>
                {mode === 'platform' ? (
                    <a href="#self-host" className={buttonClasses({ variant: 'quiet', size: 'lg' })}>
                        Self-host it
                    </a>
                ) : (
                    <Link href="/login" className={buttonClasses({ variant: 'quiet', size: 'lg' })}>
                        Sign in
                    </Link>
                )}
            </div>
            <div className="mt-[72px] flex w-full max-w-[1352px] flex-col items-center rounded-[12px] bg-sidebar p-12 max-[1279px]:p-6 max-[700px]:mt-12 max-[700px]:p-3">
                <ProductPicture />
                <p className="mt-4 text-small text-secondary">Sample data</p>
            </div>
        </section>
    );
}
