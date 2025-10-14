-- 0002_seed_dev_data.sql
-- Inserts a sample run with two steps for local testing

INSERT INTO
    runs (
        id,
        created_at,
        status,
        target_cli_cmdline,
        agent_mode,
        plan_hash,
        metadata
    )
VALUES (
        '00000000-0000-0000-0000-000000000001',
        now() - interval '5 minutes',
        'succeeded',
        'their-cli.exe do-thing --flag',
        'assist',
        'plan:demo:001',
        jsonb_build_object (
            'description',
            'Demo run loaded from seed data'
        )
    ) ON CONFLICT (id) DO NOTHING;

INSERT INTO
    steps (
        id,
        run_id,
        idx,
        name,
        status,
        started_at,
        finished_at,
        stdout_ref,
        stderr_ref,
        artifacts_ref,
        metadata
    )
VALUES (
        '00000000-0000-0000-0000-000000000101',
        '00000000-0000-0000-0000-000000000001',
        1,
        'Plan phase',
        'succeeded',
        now() - interval '5 minutes',
        now() - interval '4 minutes',
        'artifacts/plan.log',
        NULL,
        NULL,
        jsonb_build_object (
            'summary',
            'Plan captured successfully'
        )
    ),
    (
        '00000000-0000-0000-0000-000000000102',
        '00000000-0000-0000-0000-000000000001',
        2,
        'Apply changes',
        'succeeded',
        now() - interval '4 minutes',
        now() - interval '3 minutes',
        'artifacts/apply.log',
        'artifacts/apply.err',
        'artifacts/diff.patch',
        jsonb_build_object ('files_changed', 3)
    ) ON CONFLICT (id) DO NOTHING;

INSERT INTO
    events (
        id,
        run_id,
        step_id,
        ts,
        level,
        message_json
    )
VALUES (
        '00000000-0000-0000-0000-000000000201',
        '00000000-0000-0000-0000-000000000001',
        '00000000-0000-0000-0000-000000000101',
        now() - interval '4 minutes 50 seconds',
        'info',
        jsonb_build_object ('message', 'Plan generated')
    ),
    (
        '00000000-0000-0000-0000-000000000202',
        '00000000-0000-0000-0000-000000000001',
        '00000000-0000-0000-0000-000000000102',
        now() - interval '3 minutes 30 seconds',
        'info',
        jsonb_build_object (
            'message',
            'Apply step completed',
            'files_changed',
            3
        )
    ) ON CONFLICT (id) DO NOTHING;