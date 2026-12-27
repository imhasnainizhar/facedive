import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';
import { TypedModelFields } from './TypedModelForm';

describe('typing a model name, inside the message box or the run form (S1)', () => {
    it('is not a form of its own and cannot submit the one around it', () => {
        const out = renderToStaticMarkup(
            <TypedModelFields
                nameId="name"
                providers={['anthropic']}
                provider="anthropic"
                name="claude-new"
                onProvider={() => {}}
                onName={() => {}}
                onUse={() => {}}
            />,
        );

        expect(out).toContain('Use this model');
        expect(out).not.toContain('<form');
        expect(out).not.toContain('type="submit"');
    });
});
