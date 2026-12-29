import { BESIDE, useCinema } from '../media';
import { StoryStage } from './StoryStage';
import { StoryStills } from './StoryStills';

export function Story() {
    return useCinema(BESIDE) ? <StoryStage /> : <StoryStills />;
}
