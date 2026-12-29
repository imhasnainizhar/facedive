import type { ReactNode } from 'react';
import { Card, Change, Run, TaskRow } from './bits';
import { DesignerBack, DesignerDesk } from './DesignerArt';
import { DeveloperBack, DeveloperDesk } from './DeveloperArt';
import { EditorBack, EditorDesk } from './EditorArt';
import { Figure } from './Figure';
import { StudentBack, StudentDesk } from './StudentArt';

export type SceneSpec = {
    title: string;
    line: string;
    back: ReactNode;
    desk: ReactNode;
    person: ReactNode;
    bits: ReactNode;
};

export const SCENES: readonly SceneSpec[] = [
    {
        title: 'A run for the night',
        line: 'Put your coding agent on the calendar for tonight. Its result is on the run in the morning.',
        back: <DeveloperBack />,
        desk: <DeveloperDesk />,
        person: <Figure x={340} y={304} hair="crop" skin="#6b4735" top="#1f222a" />,
        bits: (
            <>
                <Card title="Tonight" at={0} from="40,0">
                    <Run title="Fix the sign-in test" time="01:00" />
                </Card>
                <Card title="In the morning" at={0.65} from="0,32">
                    <p className="px-2 pb-1 text-body">
                        Found the cause in the session check and fixed it. The tests pass, ready for you to read.
                    </p>
                </Card>
            </>
        ),
    },
    {
        title: 'From the board to the day',
        line: 'Write down what is left on a design and give each task a time.',
        back: <DesignerBack />,
        desk: <DesignerDesk />,
        person: <Figure x={318} y={318} hair="bun" skin="#c4927a" top="#2a2126" />,
        bits: (
            <Card title="Thursday" at={0.25} from="48,0">
                <TaskRow title="Colour pass" when="14:00" at={0.45} />
                <TaskRow title="Choose the type" when="15:30" at={0.55} />
                <TaskRow title="Redraw the cover" when="17:00" at={0.65} />
            </Card>
        ),
    },
    {
        title: 'A morning for the cut',
        line: 'Ask the agent to hold a morning for the edit, and it goes on the calendar.',
        back: <EditorBack />,
        desk: <EditorDesk />,
        person: <Figure x={372} y={314} hair="curls" skin="#4a3026" top="#1c2527" />,
        bits: (
            <>
                <Change title="Focus time: second act" detail="Fri 09:00–12:00" at={0.15} from="48,0" />
                <Card title="Friday" at={0.35} from="0,32">
                    <p className="rounded-row bg-tint-blue px-3 py-4 text-body font-medium">
                        Focus time: second act
                        <span className="block font-normal tabular-nums">09:00–12:00</span>
                    </p>
                    <TaskRow title="Send the rough cut" when="12:30" at={0.55} />
                </Card>
            </>
        ),
    },
    {
        title: 'Notes into a week',
        line: 'Give each piece of reading and writing a time, and the week becomes a short list.',
        back: <StudentBack />,
        desk: <StudentDesk />,
        person: <Figure x={350} y={308} hair="long" skin="#a5765a" top="#262322" />,
        bits: (
            <Card title="This week" at={0.2} from="48,0">
                <TaskRow title="Read chapter three" when="Mon 10:00" at={0.35} />
                <TaskRow title="Sort the notes" when="Tue 16:00" at={0.45} />
                <TaskRow title="Draft the opening" when="Wed 09:00" at={0.55} />
                <TaskRow title="Read it aloud" when="Fri 11:00" at={0.65} />
            </Card>
        ),
    },
];
