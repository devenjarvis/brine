// Parse each file with Cucumber's Gherkin parser: Exemplar specs must stay valid Gherkin.
import { readFileSync } from 'node:fs';
import { AstBuilder, GherkinClassicTokenMatcher, Parser } from '@cucumber/gherkin';
import { IdGenerator } from '@cucumber/messages';

let failed = 0;
for (const file of process.argv.slice(2)) {
	const parser = new Parser(new AstBuilder(IdGenerator.uuid()), new GherkinClassicTokenMatcher());
	try {
		const doc = parser.parse(readFileSync(file, 'utf8'));
		const rules = doc.feature.children.filter((c) => c.rule);
		const examples = rules.flatMap((r) => r.rule.children.filter((c) => c.scenario));
		const tags = examples.flatMap((e) => e.scenario.tags.map((t) => t.name));
		console.log(`ok   ${file}: ${rules.length} rules, ${examples.length} examples, tags ${tags.slice(0, 4).join(' ')}${tags.length > 4 ? ' …' : ''}`);
	} catch (err) {
		failed++;
		console.log(`FAIL ${file}: ${err.message.split('\n')[0]}`);
	}
}
process.exit(failed ? 1 : 0);
