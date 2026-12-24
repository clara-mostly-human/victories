python3 one.py c-cpu10-b25 --threads 10 --one-bits 25; sleep 3
python3 one.py c-f16bg-c8 --threads 8 --gpu 1 --gpu-min 1024 --feeders 16 --feeder-qos 9; sleep 3
python3 one.py c-f12ut-c6 --threads 6 --gpu 1 --gpu-min 1024 --feeders 12 --feeder-qos 17; sleep 3
python3 one.py c-cpu10 --threads 10
