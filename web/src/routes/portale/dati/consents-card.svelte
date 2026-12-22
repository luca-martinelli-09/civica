<script lang="ts">
	import ChevronDownIcon from '@lucide/svelte/icons/chevron-down';
	import { api, type Schemas } from '#lib/api.js';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Switch } from '#lib/components/ui/switch/index.js';
	import { date } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import NoticeDialog from './notice-dialog.svelte';

	/**
	 * I consensi della persona: lo stato, da quando, lo storico. Chi decide da sé li dà e revoca per
	 * sé, il tutore che firma per il figlio; gli obbligatori si danno ma non si revocano.
	 */
	let { profile: p }: { profile: Schemas['PortalProfile'] } = $props();
	type C = Schemas['PersonConsent'];
	const self = $derived(p.person.relation === 'self');

	const statuses: Record<string, () => string> = {
		missing: m.consent_status_missing,
		granted: m.consent_status_granted,
		revoked: m.consent_status_revoked,
		denied: m.consent_status_denied,
		pending_signature: m.consent_status_pending_signature,
		to_confirm: m.consent_status_to_confirm
	};
	const given = (c: C) => ['granted', 'to_confirm', 'pending_signature'].includes(c.status);
	const canAct = (c: C) => (self ? c.subject_decides : p.can_sign);

	// resta l'ultima chiesta mentre la finestra si chiude
	let asking = $state<{ consent: C; granted: boolean } | null>(null);
	let open = $state(false);
	let declaration = $state(false);
	const needsDeclaration = $derived(
		!!asking?.granted &&
			!self &&
			asking.consent.guardian_signature_rule === 'one_with_declaration' &&
			p.person.other_guardian
	);
	function ask(consent: C, granted: boolean) {
		declaration = false;
		asking = { consent, granted };
		open = true;
	}
	let reading = $state<C | null>(null);
	let readOpen = $state(false);
	function read(c: C) {
		reading = c;
		readOpen = true;
	}

	const save = () =>
		api(`/portal/people/${p.person.id}/consents`, {
			method: 'POST',
			body: {
				notice_id: asking!.consent.notice_id,
				granted: asking!.granted,
				declaration: needsDeclaration && declaration
			} satisfies Schemas['PortalConsentInput']
		});
	/** Un no senza un consenso prima (la casella non spuntata) è un rifiuto, non una revoca. */
	const actLabel = (history: Schemas['ConsentAct'][], i: number) =>
		history[i].granted
			? m.consents_given()
			: history.slice(0, i).some((a) => a.granted)
				? m.consents_revoked()
				: m.consents_refused();
</script>

<PageSection title={m.portal_data_consents()}>
	{#snippet description()}
		{self
			? m.portal_data_consents_hint()
			: m.portal_data_consents_guardian({ name: p.person.first_name })}
	{/snippet}
	{#if p.consents.length === 0}
		<EmptyState title={m.consents_empty()} />
	{:else}
		<ul class="-my-2 flex flex-col divide-y">
			{#each p.consents as c (c.notice_id)}
				{@const last = c.history.at(-1)}
				<li class="flex flex-col gap-2 py-3">
					<div class="flex items-start gap-3">
						<span class="flex min-w-0 flex-1 flex-col gap-1">
							<span class="font-medium">{c.title}</span>
							<span class="flex flex-wrap items-center gap-2 text-sm text-muted-foreground">
								<Badge variant={c.status === 'granted' ? 'secondary' : 'outline'}>
									{statuses[c.status]?.() ?? c.status}
								</Badge>
								{#if c.required}<Badge variant="outline">{m.portal_data_consent_required()}</Badge
									>{/if}
								{#if last}{m.portal_data_consent_since({ date: date(last.given_on) })}{/if}
							</span>
						</span>
						{#if canAct(c) && !c.required}
							<Switch
								class="mt-1"
								aria-label={c.title}
								bind:checked={() => given(c), (on) => ask(c, on)}
							/>
						{/if}
					</div>
					<Button
						variant="link"
						class="min-h-11 self-start px-0"
						onclick={() => read(c)}
						aria-label={m.portal_data_notice_read_of({ title: c.title })}
					>
						{m.portal_data_notice_read()}
					</Button>
					{#if canAct(c)}
						{#if c.required && !given(c)}
							<Button size="sm" class="self-start" onclick={() => ask(c, true)}>
								{m.portal_data_consent_give()}
							</Button>
						{:else if self && c.status === 'to_confirm'}
							<p class="text-sm">{m.portal_data_consent_confirm_hint()}</p>
							<Button size="sm" class="self-start" onclick={() => ask(c, true)}>
								{m.portal_data_consent_confirm()}
							</Button>
						{/if}
					{:else}
						<p class="text-sm text-muted-foreground">{m.portal_data_consent_cannot()}</p>
					{/if}
					{#if c.history.length}
						<details class="group text-sm">
							<summary
								class="flex min-h-11 cursor-pointer items-center text-muted-foreground outline-none focus-visible:ring-[3px] focus-visible:ring-ring"
							>
								{m.consents_history({ count: c.history.length })}
								<ChevronDownIcon
									class="ml-1 size-4 transition-transform group-open:rotate-180"
									aria-hidden="true"
								/>
							</summary>
							<ul class="flex flex-col gap-1 text-xs text-muted-foreground">
								{#each c.history.toReversed() as a (a.id)}
									<li>
										{date(a.given_on)} · {actLabel(c.history, c.history.indexOf(a))}
										· {a.given_by_name ?? m.consents_subject()}
										· {m.notices_version({ version: a.version })}
										{#if a.declaration}· {m.consents_declaration_short()}{/if}
									</li>
								{/each}
							</ul>
						</details>
					{/if}
				</li>
			{/each}
		</ul>
	{/if}
</PageSection>

<FormDialog
	bind:open
	title={asking?.granted ? m.portal_data_consent_give() : m.portal_data_consent_revoke()}
	description={[asking?.consent.title, asking?.granted ? '' : m.portal_data_consent_revoke_hint()]
		.filter(Boolean)
		.join(' · ')}
	submitLabel={m.confirm_yes()}
	destructive={!asking?.granted}
	onsubmit={save}
>
	{#if needsDeclaration}
		<Field.Field orientation="horizontal">
			<Checkbox id="dati-declaration" name="declaration" bind:checked={declaration} />
			<Field.FieldLabel for="dati-declaration" class="font-normal">
				{m.portal_enroll_declaration()}
			</Field.FieldLabel>
		</Field.Field>
	{/if}
</FormDialog>

<NoticeDialog bind:open={readOpen} person={p.person.id} consent={reading} />
