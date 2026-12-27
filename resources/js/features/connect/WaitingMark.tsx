/** How many questions from connected apps wait for an answer (BH-CON-16): a number for the eye, a sentence for a screen reader. */
export function WaitingMark({ count }: { count: number }) {
    return (
        <>
            <span
                aria-hidden="true"
                className="ml-auto min-w-[18px] flex-none rounded-tag bg-tint-grey px-1.5 text-center text-small font-medium text-text"
            >
                {count}
            </span>
            <span className="sr-only">{`, ${count} ${count === 1 ? 'question' : 'questions'} waiting`}</span>
        </>
    );
}
