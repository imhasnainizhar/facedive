import { useNarrow } from '../media';
import { LAYER_OF, STILL_DAY, STILL_ITEMS, STORY_ITEMS } from '../sample';
import { Week } from '../week/Week';
import { daysShown, keyed } from '../week/sampleWeek';
import { STEPS } from './steps';

const STILLS = keyed(STILL_ITEMS);
const STORY = keyed(STORY_ITEMS);

export function StoryStills() {
    const narrow = useNarrow();

    return (
        <section aria-labelledby="story-title" className="mx-auto mt-28 w-full max-w-[880px] px-4 md:px-8">
            <h2 id="story-title" className="sr-only">
                A sample week, layer by layer
            </h2>
            <ol className="flex flex-col gap-16">
                {STEPS.map(({ layer, title, line }, step) => (
                    <li key={layer}>
                        <h3 className="l-h3">{title}</h3>
                        <p className="mt-2 text-body text-secondary">{line}</p>
                        <div aria-hidden="true" className="mt-5">
                            <Week
                                items={
                                    narrow || layer === 'grid'
                                        ? STILLS
                                        : STORY.filter((item) => layer === 'all' || LAYER_OF[item.kind] === layer)
                                }
                                days={daysShown(narrow, STILL_DAY[step])}
                                hourHeight={34}
                                className="l-window"
                            />
                        </div>
                    </li>
                ))}
            </ol>
        </section>
    );
}
