<script lang="ts">
	import { invalidateAll } from '$app/navigation';
	import FileDownIcon from '@lucide/svelte/icons/file-down';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Esportazioni personalizzate salvate e storico dei file preparati o inviati. */
	let {
		exports,
		listName,
		current,
		onopen
	}: {
		exports: Schemas['Exports'];
		listName: (code: string) => string;
		/** Il modello aperto adesso nella pagina. */
		current: string;
		onopen: (t: Schemas['ExportTemplate']) => void;
	} = $props();

	let error = $state<string | null>(null);
	const when = (d: string) =>
		new Date(d).toLocaleString(getLocale(), { dateStyle: 'medium', timeStyle: 'short' });
	const statuses: Record<string, () => string> = {
		queued: m.exp_run_queued,
		done: m.exp_run_done,
		failed: m.exp_run_failed
	};

	async function background(id: string) {
		error = null;
		try {
			await api(`/export-templates/${id}/runs`, { method: 'POST' });
			await invalidateAll();
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		}
	}
</script>

{#if error}<ErrorAlert message={error} />{/if}

<Card.Root>
	<Card.Header>
		<Card.Title><h2>{m.exp_saved()}</h2></Card.Title>
		<Card.Description>{m.exp_saved_hint()}</Card.Description>
	</Card.Header>
	<Card.Content>
		{#if exports.templates.length === 0}
			<p class="text-sm text-muted-foreground">{m.exp_none()}</p>
		{:else}
			<ul class="flex flex-col divide-y">
				{#each exports.templates as t (t.id)}
					<li class="flex flex-wrap items-center gap-2 py-2 text-sm">
						<span class="min-w-48 flex-1">
							<span class="block font-medium">{t.name}</span>
							<span class="text-muted-foreground">
								{listName(t.dataset)} · {t.format.toUpperCase()}
								{#if t.schedule_day}
									· <Badge variant="secondary">{m.exp_monthly({ day: t.schedule_day })}</Badge>
									{t.recipients.join(', ')}
								{/if}
							</span>
						</span>
						<Button
							size="sm"
							variant={t.id === current ? 'secondary' : 'ghost'}
							onclick={() => onopen(t)}
						>
							{m.exp_open()}
						</Button>
						<Button
							size="sm"
							variant="outline"
							href={`/api/export-templates/${t.id}/file`}
							download
						>
							<FileDownIcon data-icon="inline-start" />
							{m.exp_download_now()}
						</Button>
						<Button size="sm" variant="ghost" onclick={() => background(t.id)}>
							{m.exp_background()}
						</Button>
					</li>
				{/each}
			</ul>
		{/if}
	</Card.Content>
</Card.Root>

<Card.Root>
	<Card.Header>
		<Card.Title><h2>{m.exp_runs()}</h2></Card.Title>
		<Card.Description>{m.exp_runs_hint()}</Card.Description>
		<Card.Action>
			<Button size="sm" variant="ghost" onclick={() => invalidateAll()}>{m.exp_refresh()}</Button>
		</Card.Action>
	</Card.Header>
	<Card.Content>
		{#if exports.runs.length === 0}
			<p class="text-sm text-muted-foreground">{m.exp_no_runs()}</p>
		{:else}
			<ul class="flex flex-col divide-y">
				{#each exports.runs as r (r.id)}
					<li class="flex flex-wrap items-center gap-2 py-2 text-sm">
						<span class="flex-1">
							<span class="block font-medium">{r.template_name}</span>
							<span class="text-muted-foreground">
								{when(r.created_at)} ·
								{r.trigger === 'schedule' ? m.exp_by_email() : m.exp_by_hand()}
								{#if r.rows != null}· {m.exp_rows({ count: r.rows })}{/if}
							</span>
						</span>
						<Badge variant={r.status === 'failed' ? 'destructive' : 'secondary'}>
							{statuses[r.status]?.() ?? r.status}
						</Badge>
						{#if r.status === 'done'}
							<Button size="sm" variant="outline" href={`/api/export-runs/${r.id}/file`} download>
								<FileDownIcon data-icon="inline-start" />
								{r.file_name}
							</Button>
						{/if}
					</li>
				{/each}
			</ul>
		{/if}
	</Card.Content>
</Card.Root>
